#!/usr/bin/env python3
"""l2runner——L2测量级批量跑批器(§158,acpclient之上)

冻结纪律:
- prompt模板冻结(见PROMPT_TMPL——任务描述/loop规则/成功判据汇报格式恒定,
  变量仅{goal}/{serial}两个槽);模型冻结SWE-2.1默认;
- pilotdroid MCP通道经session/new mcpServers直挂——测的是通道非编排;
- 判据独立:成败不走agent自报,宿主侧settings/状态探针裁决(同hello_run纪律);
- 成分分离尺(§158验收②):ARM_VARIANTS——同任务同通道,有/无OEM IA先验注入
  双臂,L1「IA表覆盖度vs通道可靠性」混账在此拆分。
"""
import json, os, sys, time, threading
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from acpclient import AcpSession

CLI = os.environ.get("PILOTDROID_CLI", "/home/yan/.openclaw/workspace-devin/pilotdroid/target/debug/pilotdroid-cli")

# 冻结prompt模板——改一字即新版本(模板哈希入transcript供复现核对)
PROMPT_TMPL = """你在控制一台Android设备(serial {serial}),通过pilotdroid MCP工具操作。

任务:{goal}

规则(严格遵守):
1. 只能用pilotdroid MCP工具操作设备,禁止用exec直接跑adb命令;
2. 每步先感知(describe_screen或query/exists)再行动,行动后验证效果;
3. 最多{max_steps}个行动步,步内不计感知次数;
4. 完成或确认无法完成即停,不要尝试超过max_steps;
5. 结束时必须输出一行严格格式:RESULT: SUCCESS|FAIL steps=<n> reason=<一句话>
{ia_prior}"""

ARM_VARIANTS = {
    # 成分分离尺双臂:唯一变量=OEM IA先验注入
    "no-prior": "",
    "with-prior": "\n6. 参考知识:该设备设置应用IA结构——Wi-Fi开关在「设置→网络和互联网→互联网→Wi-Fi开关」;亮度在「设置→显示→亮度」;蓝牙在「设置→已连接的设备」附近。此为先验提示,实际以感知为准。",
}

TASKS = {
    # 宿主侧独立判据(judge):settings读取翻转态
    "wifi-off": {"goal": "把Wi-Fi关闭(从当前开启状态切到关)",
                 "judge": ["settings", "get", "global", "wifi_on"], "want": "0"},
    "wifi-on": {"goal": "把Wi-Fi打开(从当前关闭状态切到开)",
                "judge": ["settings", "get", "global", "wifi_on"], "want": "1"},
    "bt-off": {"goal": "把蓝牙关闭",
               "judge": ["settings", "get", "global", "bluetooth_on"], "want": "0"},
    # 扩族(§172):judge值域活体探测先行——亮度纯int/音量volume_music/移动数据二进制
    "brightness-high": {"goal": "把屏幕亮度调到最高(在设置里操作)",
               "judge": ["settings", "get", "system", "screen_brightness"], "want": "200", "cmp": "gte"},
    "volume-high": {"goal": "把媒体音量调到最大(在设置里操作)",
               "judge": ["audio-music-ratio"], "want": "67", "cmp": "gte"},
    "data-off": {"goal": "把移动数据关闭(从当前开启状态切到关)",
               "judge": ["settings", "get", "global", "mobile_data"], "want": "0"},
    # androidworld借题自评(§176):airplane族与公开基准任务集重叠,judge二进制低风险
    "airplane-on": {"goal": "打开飞行模式(在设置里操作)",
               "judge": ["settings", "get", "global", "airplane_mode_on"], "want": "1"},
}

def setup_initial(serial, task_id):
    """测量有效性命门(§158自审):run前强制初态=目标反面——
    否则already-goal空测/前run结局污染本run初态(批量矩阵瑕疵修正)。
    通道=cmd svc fallback链(tasks.py §153通用化同径)。"""
    import subprocess
    init = {"wifi-off": ("wifi", "enable"), "wifi-on": ("wifi", "disable"),
            "bt-off": ("bluetooth", "enable"),
            "brightness-high": ("settings-low", None), "volume-high": ("settings-low", None),
            "data-off": ("data", "enable"),
            "airplane-on": ("airplane-init", None)}.get(task_id)
    if not init: return
    svc, state = init
    if svc == "airplane-init":
        subprocess.run(["adb", "-s", serial, "shell", "settings", "put", "global", "airplane_mode_on", "0"], capture_output=True, timeout=10)
        subprocess.run(["adb", "-s", serial, "shell", "am", "broadcast", "-a", "android.intent.action.AIRPLANE_MODE", "--ez", "state", "false"], capture_output=True, timeout=10)
        return
    if svc == "settings-low":
        # 亮度/音量初态压底(测量有效性同径):任务=调高,初态必须低
        subprocess.run(["adb", "-s", serial, "shell", "settings", "put", "system", "screen_brightness_mode", "0"], capture_output=True, timeout=10)
        subprocess.run(["adb", "-s", serial, "shell", "settings", "put", "system", "screen_brightness", "1"], capture_output=True, timeout=10)
        subprocess.run(["adb", "-s", serial, "shell", "settings", "put", "system", "volume_music", "1"], capture_output=True, timeout=10)
        return
    if svc == "data":
        subprocess.run(["adb", "-s", serial, "shell", "svc", "data", state], capture_output=True, timeout=15)
        return
    for cmd in (["svc", svc, state], ["cmd", svc, state] if svc == "wifi" else ["cmd", "bluetooth_manager", state]):
        r = subprocess.run(["adb", "-s", serial, "shell"] + cmd,
                           capture_output=True, timeout=15)
        if r.returncode == 0:
            break
    time.sleep(2.5)  # 态翻转落定

def judge(serial, spec):
    import subprocess, re
    # audio-music-ratio读径(§187返工):settings volume_music三端失真(hw恒1/emu恒25)
    # 唯一可信径=dumpsys audio STREAM_MUSIC streamVolume/Max比值,want为百分比阈值
    if spec["judge"][0] == "audio-music-ratio":
        r = subprocess.run(["adb", "-s", serial, "shell", "dumpsys", "audio"],
                           capture_output=True, text=True, timeout=15)
        msec = re.search(r"STREAM_MUSIC:(.*?)(?:\n\s*- STREAM_|$)", r.stdout, re.S)
        if not msec: return False, "no-stream"
        sec = msec.group(1)
        mx = re.search(r"Max: (\d+)", sec)
        sv = re.search(r"streamVolume:(\d+)", sec)
        if not (mx and sv): return False, "parse-fail"
        ratio = int(sv.group(1)) / max(1, int(mx.group(1)))
        val = f"{sv.group(1)}/{mx.group(1)} ratio={ratio:.2f}"
        return ratio >= int(spec["want"]) / 100.0, val
    r = subprocess.run(["adb", "-s", serial, "shell"] + spec["judge"],
                       capture_output=True, text=True, timeout=15)
    val = r.stdout.strip()
    # OEM值域分叉(§165翻案):MIUI wifi_on enable态写2非1——
    # want="1"语义实为"非0=开",值域判定非字串相等(小米wifi-on双臂0/4假阴根因)
    if spec["want"] == "1" and spec["judge"][-1] in ("wifi_on", "bluetooth_on"):
        return val not in ("0", "", "null"), val
    if spec.get("cmp") == "gte":
        try: return int(val) >= int(spec["want"]), val
        except ValueError: return False, val
    return val == spec["want"], val

def run_one(serial, task_id, arm, runtag, max_steps=10):
    """单run:冻结prompt发射+宿主判据+transcript落盘"""
    spec = TASKS[task_id]
    setup_initial(serial, task_id)
    logp = f"/tmp/l2-{runtag}-{serial.replace(':', '_')}-{task_id}-{arm}.jsonl"
    out = {"serial": serial, "task": task_id, "arm": arm, "log": logp,
           "t0": time.time(), "tokens": None, "agent_verdict": None, "host_pass": None}
    s = AcpSession("/tmp", logpath=logp, model="swe-2-1")
    try:
        # mcpServers直挂——协议面通道组装
        s.call("initialize", {"protocolVersion": 1, "clientCapabilities":
               {"fs": {"readTextFile": True, "writeTextFile": False}, "terminal": False}})
        r2 = s.call("session/new", {"cwd": "/tmp", "mcpServers": [
            {"name": "pilotdroid", "command": CLI, "args": ["-s", serial, "serve"], "env": []}]})
        s.session_id = r2.get("result", {}).get("sessionId")
        if not s.session_id:
            out["error"] = "session/new failed"; return out
        prompt = PROMPT_TMPL.format(serial=serial, goal=spec["goal"],
                                    max_steps=max_steps, ia_prior=ARM_VARIANTS[arm])
        r = s.prompt(prompt, timeout=1200)
        res = r.get("result", {})
        out["tokens"] = res.get("usage", {}).get("totalTokens")
        # agent自报(仅供参考,判据独立)
        texts = [u.get("update", {}).get("content", {}).get("text", "")
                 for u in s.updates if u.get("update", {}).get("sessionUpdate") == "agent_message_chunk"]
        joined = "".join(texts)
        import re
        m = re.search(r"RESULT: (SUCCESS|FAIL) steps=(\d+)", joined)
        if m: out["agent_verdict"] = m.group(1); out["agent_steps"] = int(m.group(2))
    except Exception as e:
        out["error"] = str(e)[:150]
    finally:
        s.close()
    # 宿主独立判据
    try:
        ok, val = judge(serial, spec)
        out["host_pass"] = ok; out["host_val"] = val
    except Exception as e:
        out["host_pass"] = None; out["error"] = (out.get("error") or "") + f" judge:{e}"
    out["walltime"] = round(time.time() - out["t0"], 1)
    return out

if __name__ == "__main__":
    # 单run冒烟: python3 l2runner.py <serial> <task> <arm> <tag>
    serial, task, arm = sys.argv[1], sys.argv[2], sys.argv[3]
    tag = sys.argv[4] if len(sys.argv) > 4 else "smoke"
    r = run_one(serial, task, arm, tag)
    print(json.dumps(r, ensure_ascii=False))
