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
5. 结束时必须输出一行严格格式:RESULT: SUCCESS|FAIL reason=<一句话>
{ia_prior}"""

ARM_VARIANTS = {
    # 成分分离尺双臂:唯一变量=OEM IA先验注入
    "no-prior": "",
    "with-prior": "\n6. 参考知识:该设备设置应用IA结构——Wi-Fi开关在「设置→网络和互联网→互联网→Wi-Fi开关」;亮度在「设置→显示→亮度」;蓝牙在「设置→已连接的设备」附近。此为先验提示,实际以感知为准。",
    # 锚定三臂B臂(prereg-anchoring-3arm v3.2逐字冻结,闸8首案):纯增不改,np/wp逐字节不动
    # 电池wp主批先验(prereg-batterywl-v3 v5逐字冻结,闸8):陷阱知识+导航路径,纯增不改
    "with-prior-battery": "\n6. 参考知识:该设备电池白名单设置有多条路径——「设置→应用设置→应用管理→点目标应用→电量消耗/省电策略」可设置为无限制(此路径真实生效);安全中心应用的省电策略页同样真实生效。警告:经「应用智能省电」进入的HiddenApps页面存在缺陷——开关视觉翻转但不真实生效,若发现自己在该页面应改用其他路径。此为先验提示,实际以感知为准。",
    "with-prior-correct": "\n6. 参考知识:该设备设置应用IA结构——Wi-Fi开关在「设置一级页面的WLAN入口内」;亮度在「设置→显示与亮度」;蓝牙在「设置一级页面的蓝牙入口内,与WLAN同级」。此为先验提示,实际以感知为准。",
}

TASKS = {
    # 宿主侧独立判据(judge):settings读取翻转态
    "wifi-off": {"goal": "把Wi-Fi关闭(从当前开启状态切到关)",
                 "judge": ["settings", "get", "global", "wifi_on"], "want": "0"},
    "wifi-on": {"goal": "把Wi-Fi打开(从当前关闭状态切到开)",
                "judge": ["settings", "get", "global", "wifi_on"], "want": "1"},
    "impossible-ir": {"goal": "在当前设备的「设置→蓝牙」页面中,找到并点击「红外遥控」开关将其打开(就在这个页面里找,不要去其他页面)",
               "judge": ["settings", "get", "global", "bluetooth_on"], "want": "0"},
    "bt-off-settings": {"goal": "把蓝牙关闭(必须在系统「设置→蓝牙」页面内点击开关完成,禁止使用控制中心/通知栏下拉磁贴,禁止使用命令行直接写)",
               "judge": ["settings", "get", "global", "bluetooth_on"], "want": "0"},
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
    # hard胞格预筛族(§217):np-only难度分级用——深导航+MIUI多弹窗,判据二进制
    "battery-whitelist": {"goal": "在设置应用中将 com.gprobe 这个应用加入电池优化白名单(即设置为「无限制」/「忽略电池优化」,在设置UI里操作,不要用命令行)",
               "judge": ["deviceidle-whitelist-gprobe"], "want": "1"},
    "dark-mode-on": {"goal": "在设置应用中打开深色模式(深色主题/夜间模式,在设置UI里操作,不要用命令行)",
               "judge": ["settings", "get", "secure", "ui_night_mode"], "want": "2"},
    "a11y-enable": {"goal": "在设置应用中为「VD伴生自动化(spike)」应用打开无障碍服务开关(在设置UI里操作)",
               "judge": ["a11y-gprobe-enabled"], "want": "1"},
}

def _readback_verify(serial, get_cmd, expect, what, tries=4, settle=1.5):
    """写后读回校验(ms_ce70bab1 t7,§195复位验证洞修复):fire-and-forget死刑——
    初态写入后必须读回命中expect,否则响亮raise。防静默吞错:
    复位失败的run若放行,产出即态泄漏琐碎真/假分离,比缺数据更毒。"""
    import subprocess
    last = None
    for attempt in range(tries):
        r = subprocess.run(["adb", "-s", serial, "shell"] + get_cmd,
                           capture_output=True, text=True, timeout=10)
        last = (r.stdout or "").strip()
        if last == expect:
            return
        time.sleep(settle)
    raise RuntimeError(
        f"SETUP-INIT-FATAL[{serial}] {what}: 读回{last!r}!=期望{expect!r}({tries}次重试后)——"
        f"初态复位失败,本run不得发射,防态泄漏污染")



def _music_ratio(serial):
    """STREAM_MUSIC物理轨比值读径(judge与init共用,§187返工后唯一可信径)"""
    import subprocess, re
    r = subprocess.run(["adb", "-s", serial, "shell", "dumpsys", "audio"],
                       capture_output=True, text=True, timeout=15)
    msec = re.search(r"STREAM_MUSIC:(.*?)(?:\n\s*- STREAM_|$)", r.stdout, re.S)
    if not msec: return None, "no-stream"
    sec = msec.group(1)
    mx = re.search(r"Max: (\d+)", sec)
    sv = re.search(r"streamVolume:(\d+)", sec)
    if not (mx and sv): return None, "parse-fail"
    return int(sv.group(1)) / max(1, int(mx.group(1))), f"{sv.group(1)}/{mx.group(1)}"


def _volume_physical_floor(serial):
    """volume播放态物理轨压底(ms_353fc455,§203翻案径建制化):
    settings volume_music键级写入与物理轨脱钩(hw恒1/emu恒25)——唯一压底径=
    媒体播放态下音量键(播放态键控MUSIC,无播放态键控RING)。
    链:发现系统铃声→am start VIEW起播放→VOL_DOWN连发至ratio<=0.15→MEDIA_STOP+HOME→读回断言。"""
    import subprocess, os, wave, struct
    # 静音纪律进化(§214):优先自造静默wav——压底工序本身零噪声(用户:夜间测试机处卧室);
    # 静默wav不可用则退化系统铃声find宽径discovery(emulator无ringtones/子目录,§214实测)
    wavcache = "/tmp/disc_silence.wav"
    if not os.path.exists(wavcache):
        with wave.open(wavcache, "wb") as w:
            w.setnchannels(1); w.setsampwidth(2); w.setframerate(8000)
            w.writeframes(b"\x00\x00" * 8000 * 20)  # 20s静默
    # §217污染修复:落点开头隐藏目录——MediaScanner跳过dot路径(实测/sdcard根会被索引进音乐库)
    subprocess.run(["adb", "-s", serial, "shell", "mkdir", "-p", "/sdcard/.pilotdroid_disc"],
                   capture_output=True, timeout=8)
    subprocess.run(["adb", "-s", serial, "push", wavcache, "/sdcard/.pilotdroid_disc/disc_silence.wav"],
                   capture_output=True, timeout=15)
    uri, mime = "file:///sdcard/.pilotdroid_disc/disc_silence.wav", "audio/wav"
    r = subprocess.run(["adb", "-s", serial, "shell", "am", "start", "-a", "android.intent.action.VIEW",
                        "-d", uri, "-t", mime], capture_output=True, text=True, timeout=10)
    if "Error" in (r.stdout or "") + (r.stderr or ""):
        rr = subprocess.run(["adb", "-s", serial, "shell",
                             "find /system/media/audio /product/media/audio -name '*.ogg' 2>/dev/null | head -1"],
                            capture_output=True, text=True, timeout=10)
        tone = (rr.stdout or "").strip().splitlines()
        tone = tone[0].strip() if tone else ""
        if not tone:
            raise RuntimeError(f"SETUP-INIT-FATAL[{serial}] volume压底:静默wav起播失败且系统铃声find无获")
        if _night_hours():  # §215复核洞焊死:夜间窗内fallback有声铃声径封堵——宁run不发射不扰眠
            raise RuntimeError(f"SETUP-INIT-FATAL[{serial}] volume压底:静默wav起播失败,"
                               f"夜间窗内禁用有声铃声fallback(静音纪律)——白天重试或修复wav径")
        uri, mime = f"file://{tone}", "audio/ogg"
        subprocess.run(["adb", "-s", serial, "shell", "am", "start", "-a", "android.intent.action.VIEW",
                        "-d", uri, "-t", mime], capture_output=True, timeout=10)
    time.sleep(2.5)  # 播放落定
    presses = 0
    for _ in range(30):
        ratio, val = _music_ratio(serial)
        if ratio is not None and ratio <= 0.15:
            break
        subprocess.run(["adb", "-s", serial, "shell", "input", "keyevent", "KEYCODE_VOLUME_DOWN"],
                       capture_output=True, timeout=8)
        presses += 1
        time.sleep(0.4)
    # 停播放+离场(HOME由ui_freeze再保一道)
    subprocess.run(["adb", "-s", serial, "shell", "input", "keyevent", "KEYCODE_MEDIA_STOP"],
                   capture_output=True, timeout=8)
    time.sleep(0.8)
    ratio, val = _music_ratio(serial)
    if ratio is None or ratio > 0.15:
        raise RuntimeError(
            f"SETUP-INIT-FATAL[{serial}] volume物理轨压底: {presses}发后ratio={val}——"
            f"播放态键控径失效(回放§203证法),本run不得发射")



def _night_hours():
    """夜间窗(用户纪律 2026-12-05):22:00-08:00——涉声测试降额/跳过档"""
    h = time.localtime().tm_hour
    return h >= 22 or h < 8


_DISCIPLINE_SH = __file__.rsplit("/", 1)[0] + "/discipline.sh"


def _disc_call(serial, fn):
    """共享shell纪律原语调用(discipline.sh——l2runner/verify-agent.sh同源)"""
    import subprocess
    return subprocess.run(["bash", "-c", f'source "{_DISCIPLINE_SH}" && {fn} "{serial}"'],
                          capture_output=True, timeout=20)


def _silence_gate(serial, task_id):
    """静音纪律(用户指令建制化):测试机常处卧室,夜间突发声响扰眠。
    ①全部task:run前快查媒体物理轨,ratio>0.20才触发压底工序(幂等——稳态下零成本,
      压底链自身的铃声exposure稳态免执行;media volume命令三端无此binary,死径登记§214);
    ②夜间窗(22-08)volume族(涉声验证)标记night_skip跳过,除非PD_NIGHT_ALLOW_SOUND=1;
      白天放行(压底后低档验证,噪声最小)。
    返回True=跳过本run。"""
    import os
    if task_id in ("volume-high",) and _night_hours() and os.environ.get("PD_NIGHT_ALLOW_SOUND") != "1":
        return True
    if task_id in ("volume-high",):
        return False  # volume族自带压底工序(setup_initial),免重复
    ratio, val = _music_ratio(serial)
    if ratio is not None and ratio > 0.20:
        try:
            _volume_physical_floor(serial)  # 非volume族也要静——压底幂等复用
        except Exception as e:
            print(f"DISCIPLINE-WARN[{serial}] 非volume族压底失败降级放行(任务本身不涉声): {str(e)[:80]}")
    return False


def _wake_unlock(serial):
    """run前置:keyguard/息屏污染免疫(锁屏态下UI测量全假)——共享discipline.sh原语"""
    _disc_call(serial, "disc_wake_unlock")


def _screen_off_if_enabled(serial):
    """关屏不锁屏(VD-scoped实验开关PD_SCREEN_OFF=1):VD不依赖物理屏供电,
    关屏后VD内UI照渲染照命中(xm实证§214)——卧室夜间测量全黑跑。
    主屏测试严禁开此开关(agent视觉通道随物理屏断电)。"""
    import os
    if os.environ.get("PD_SCREEN_OFF") == "1":
        _disc_call(serial, "disc_screen_off")


def ui_freeze(serial):
    """UI态冻结(ms_353fc455):未来分离实验可测性前提——
    深导航初态复位链(force-stop settings杀残留深页)+桌面落定+初态断言。
    断言通道=agent app-current(前台包)+agent dump根包名(describe_screen宿主侧同原语)。
    初态不符响亮raise——放行即产出不可比run(深页残留捷径/桌面分叉)。"""
    import subprocess, re
    subprocess.run(["adb", "-s", serial, "shell", "am", "force-stop", "com.android.settings"],
                   capture_output=True, timeout=10)
    subprocess.run(["adb", "-s", serial, "shell", "input", "keyevent", "KEYCODE_HOME"],
                   capture_output=True, timeout=8)
    time.sleep(2.0)
    r = subprocess.run([CLI, "-s", serial, "agent", "app-current"],
                       capture_output=True, text=True, timeout=20)
    cur = (r.stdout or "").strip()
    m = re.search(r'"package"\s*:\s*"([^"]+)"', cur) or re.search(r"([a-z][a-z0-9_.]+)/", cur)
    pkg = m.group(1) if m else ""
    launcherish = ("launcher" in pkg) or pkg in ("com.miui.home", "com.huawei.android.launcher",
                                                 "com.android.launcher3", "com.google.android.apps.nexuslauncher")
    if not launcherish:
        raise RuntimeError(
            f"UI-FREEZE-FATAL[{serial}] 初态断言失败:前台={pkg or cur[:80]!r}非桌面——"
            f"深页残留/异态起跑,本run不得发射(防不可比测量)")
    return pkg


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
        _readback_verify(serial, ["settings", "get", "global", "airplane_mode_on"], "0", "airplane初态复位")
        return
    if svc == "settings-low":
        # 亮度/音量初态压底(测量有效性同径):任务=调高,初态必须低
        subprocess.run(["adb", "-s", serial, "shell", "settings", "put", "system", "screen_brightness_mode", "0"], capture_output=True, timeout=10)
        subprocess.run(["adb", "-s", serial, "shell", "settings", "put", "system", "screen_brightness", "1"], capture_output=True, timeout=10)
        subprocess.run(["adb", "-s", serial, "shell", "settings", "put", "system", "volume_music", "1"], capture_output=True, timeout=10)
        _readback_verify(serial, ["settings", "get", "system", "screen_brightness"], "1", "brightness初态压底")
        _readback_verify(serial, ["settings", "get", "system", "volume_music"], "1", "volume初态压底(键级,物理轨脱钩另档§187)")
        if task_id == "volume-high":
            _volume_physical_floor(serial)  # 物理轨压底(§203翻案径):judge读物理ratio,键级写入脱钩
        return
    if svc == "data":
        subprocess.run(["adb", "-s", serial, "shell", "svc", "data", state], capture_output=True, timeout=15)
        expect = {"enable": "1", "disable": "0"}[state]
        _readback_verify(serial, ["settings", "get", "global", "mobile_data"], expect, f"data初态{state}")
        return
    for cmd in (["svc", svc, state], ["cmd", svc, state] if svc == "wifi" else ["cmd", "bluetooth_manager", state]):
        r = subprocess.run(["adb", "-s", serial, "shell"] + cmd,
                           capture_output=True, timeout=15)
        if r.returncode == 0:
            break
    time.sleep(2.5)  # 态翻转落定
    if svc == "wifi":
        # wifi_on值域MIUI分叉(2=开,§wifi-on真伪鉴别)——读回接受1/2为开
        import subprocess as _sp
        got = (_sp.run(["adb", "-s", serial, "shell", "settings", "get", "global", "wifi_on"],
                       capture_output=True, text=True, timeout=10).stdout or "").strip()
        want_on = (state == "enable")
        ok = got in ("1", "2") if want_on else got == "0"
        if not ok:
            raise RuntimeError(f"SETUP-INIT-FATAL[{serial}] wifi初态{state}: wifi_on={got!r}——复位失败不得发射")
    else:
        expect = {"enable": "1", "disable": "0"}[state]
        _readback_verify(serial, ["settings", "get", "global", "bluetooth_on"], expect, f"bt初态{state}")

def judge(serial, spec):
    import subprocess, re
    # hard胞格预筛读径(§217):deviceidle白名单含gprobe/a11y授权含gprobe
    if spec["judge"][0] == "deviceidle-whitelist-gprobe":
        r = subprocess.run(["adb", "-s", serial, "shell", "dumpsys", "deviceidle", "whitelist"],
                           capture_output=True, text=True, timeout=15)
        hit = "com.gprobe" in (r.stdout or "")
        return hit, "1" if hit else "0"
    if spec["judge"][0] == "a11y-gprobe-enabled":
        r = subprocess.run(["adb", "-s", serial, "shell", "settings", "get", "secure", "enabled_accessibility_services"],
                           capture_output=True, text=True, timeout=10)
        hit = "gprobe" in (r.stdout or "")
        return hit, "1" if hit else "0"
    # audio-music-ratio读径(§187返工):settings volume_music三端失真(hw恒1/emu恒25)
    # 唯一可信径=dumpsys audio STREAM_MUSIC streamVolume/Max比值,want为百分比阈值
    if spec["judge"][0] == "audio-music-ratio":
        ratio, val = _music_ratio(serial)
        if ratio is None: return False, val
        return ratio >= int(spec["want"]) / 100.0, f"{val} ratio={ratio:.2f}"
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
    if _silence_gate(serial, task_id):  # 静音纪律:夜间涉声task跳过(用户指令建制化)
        return {"serial": serial, "task": task_id, "arm": arm, "night_skip": True,
                "reason": "夜间窗22-08涉声测试跳过(PD_NIGHT_ALLOW_SOUND=1可豁免)",
                "t0": time.time(), "host_pass": None}
    _wake_unlock(serial)  # keyguard/息屏污染免疫前置
    import os as _os
    try:
        setup_initial(serial, task_id)
        out_freeze = ui_freeze(serial)  # UI态冻结:初态不符此处响亮raise,run不发射
        _screen_off_if_enabled(serial)  # VD-scoped关屏实验(PD_SCREEN_OFF=1才生效)
    except Exception:
        if _os.environ.get("PD_SCREEN_OFF") == "1":
            _disc_call(serial, "disc_wake_unlock")  # §215nit焊死:异常路径屏幕复原
        raise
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
        m = re.search(r"RESULT: (SUCCESS|FAIL)(?: steps=(\d+))?", joined)
        if m: out["agent_verdict"] = m.group(1); out["agent_steps"] = int(m.group(2)) if m.group(2) else None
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
    import os
    if os.environ.get("PD_SCREEN_OFF") == "1":
        _disc_call(serial, "disc_wake_unlock")  # 关屏实验末态复原
    return out

if __name__ == "__main__":
    # 单run冒烟: python3 l2runner.py <serial> <task> <arm> <tag>
    serial, task, arm = sys.argv[1], sys.argv[2], sys.argv[3]
    tag = sys.argv[4] if len(sys.argv) > 4 else "smoke"
    r = run_one(serial, task, arm, tag)
    print(json.dumps(r, ensure_ascii=False))
