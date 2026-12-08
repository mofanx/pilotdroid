#!/usr/bin/env python3
"""product loop v0 — sense→act→oracle-verify→report 产品循环骨架
(l2runner核验内核_readback_verify/judge的产品化抽取)
任务spec(JSON): {"name":..., "steps":[{"act":{...}, "oracle":{"cmd":..., "expect":...}}]}
act类型: shell(adb shell命令) / tap(gprobe坐标注入) / tap_text(uia11y精确文本)
oracle: adb shell只读命令回读,expect支持正则;每一步oracle不过=FAIL诚实报证据
用法: python3 product_loop.py <serial> <spec.json> [--report out.json]
失败哲学: FAIL不是异常是一等公民——证据链(每步act/oracle原始输出)全量入报告
"""
import subprocess, sys, json, time, re

def sh(serial, cmd, timeout=10):
    try:
        r = subprocess.run(["adb", "-s", serial, "shell", cmd], capture_output=True, timeout=timeout)
        return r.stdout.decode(errors="replace").replace("\r", "").strip(), r.returncode
    except Exception as e:
        return f"ERR:{e}", 1

def act_step(serial, act):
    kind = act["type"]
    if kind == "shell":
        out, rc = sh(serial, act["cmd"])
        return {"kind": kind, "cmd": act["cmd"], "out": out[:200], "rc": rc}
    if kind == "tap":
        try:
            x, y = int(act["x"]), int(act["y"])  # 数值强转=shell拼接硬规则合规(坐标必须数字)
        except (TypeError, ValueError):
            return {"kind": kind, "err": f"坐标非数值:x={act.get('x')!r} y={act.get('y')!r}", "fatal": True}
        cmd = f"am broadcast -a com.gprobe.TAP --ei did 0 --ef x {x} --ef y {y} --ei dur 60"
        out, rc = sh(serial, cmd)
        return {"kind": kind, "x": act["x"], "y": act["y"], "rc": rc}
    if kind == "power":
        # panel-off/on正式原语(agent≥0.7.6本体T_POWER,§287):agent socket优先,
        # spw.jar探针兜底;panel灭而mWakefulness保Awake,物理oracle=mScreenAcquired。
        # W3校验:mode硬白名单{off,on}映射常量0/2,外部输入零拼接。
        mode = act.get("mode", "off")
        if mode not in ("off", "on"):
            return {"kind": kind, "mode": mode, "fatal": True, "out": "BADREQ:mode must be off|on", "rc": 1}
        mn = 0 if mode == "off" else 2
        try:
            import sys as _s
            _s.path.insert(0, act.get("_agent_scripts", "/home/yan/.openclaw/workspace-devin/pilotdroid/agent/scripts"))
            from agent_client import Agent
            port = int(act.get("agent_port", 17933))
            c = Agent(port=port); c.connect()
            r = c.power(mn).get("payload", {})
            return {"kind": kind, "mode": mode, "via": "agent-body", "out": str(r)[:120], "rc": 0 if r.get("ok") else 1}
        except Exception as e:
            out, rc = sh(serial, "CLASSPATH=/data/local/tmp/spw.jar app_process /data/local/tmp SpikePower " + ("off" if mn == 0 else "on"))
            return {"kind": kind, "mode": mode, "via": "spw-fallback", "out": out[:120], "rc": rc, "note": str(e)[:60]}
    if kind == "tap_text":
        # uia11y精确文本定位注入(精确匹配防子串碰撞伪影;多义=报错不猜测)
        sys.path.insert(0, "/home/yan/.openclaw/workspace-devin/pilotdroid/spike/vd-a11y")
        import uia11y
        nodes, total, _pkg = uia11y.dump(serial)
        exact = [n for n in nodes if (n["text"] or "") == act["text"] or (n["desc"] or "") == act["text"]]
        if len(exact) != 1:
            return {"kind": kind, "err": f"exact-match={len(exact)}(需唯一)text={act['text']}", "fatal": True}
        n = exact[0]
        cmd = f"am broadcast -a com.gprobe.TAP --ei did 0 --ef x {n['cx']} --ef y {n['cy']} --ei dur 60"
        out, rc = sh(serial, cmd)
        return {"kind": kind, "text": act["text"], "x": n["cx"], "y": n["cy"], "rc": rc}
    if kind == "wake_unlock":
        # 前置纪律(l2runner_wake_unlock同源):设备睡着时oracle读径全空——
        # 唤醒链是测量/产品共同前置,缺它=一切oracle假FAIL
        sh(serial, "input keyevent KEYCODE_WAKEUP")
        sh(serial, "wm dismiss-keyguard")
        time.sleep(1.5)
        return {"kind": kind}
    if kind == "wait":
        time.sleep(act.get("sec", 1.5))
        return {"kind": kind}
    return {"kind": kind, "err": "unknown act type"}

def oracle_verify(serial, oracle, tries=4, settle=1.5):
    """readback重试内核(l2runner_readback_verify同源)——物理态迁移有延迟,
    单次read在transition窗口内会假FAIL(judge时窗教训的产品侧复现)"""
    expect = oracle["expect"]
    out, rc = "", 1
    for t in range(tries):
        out, rc = sh(serial, oracle["cmd"])
        if re.search(expect, out):
            return {"cmd": oracle["cmd"], "expect": expect, "actual": out[:200],
                    "pass": True, "what": oracle.get("what", oracle["cmd"]), "tries_used": t + 1}
        time.sleep(settle)
    return {"cmd": oracle["cmd"], "expect": expect, "actual": out[:200],
            "pass": False, "what": oracle.get("what", oracle["cmd"]), "tries_used": tries}

def run(serial, spec, report_path=None):
    report = {"serial": serial, "task": spec["name"], "ts": int(time.time()), "steps": []}
    allpass = True
    for i, step in enumerate(spec["steps"]):
        entry = {"i": i, "act": act_step(serial, step["act"])}
        if entry["act"].get("fatal"):
            allpass = False
            entry["fail_reason"] = "act层致命:" + entry["act"]["err"]
        if "oracle" in step:
            ov = oracle_verify(serial, step["oracle"])
            entry["oracle"] = ov
            if not ov["pass"]:
                allpass = False
                entry["fail_reason"] = f"oracle失配:expect={ov['expect']} actual={ov['actual'][:100]}"
        report["steps"].append(entry)
        if not allpass:
            report["steps_remaining_skipped"] = len(spec["steps"]) - i - 1
            break  # 失败即停,不续跑污染后续oracle语义
    report["result"] = "SUCCESS" if allpass else "FAIL"
    report["honesty"] = "oracle=host物理回读,非agent自报;FAIL附全证据链"
    txt = json.dumps(report, ensure_ascii=False, indent=1)
    if report_path:
        open(report_path, "w").write(txt)
    print(txt)
    return 0 if allpass else 1

if __name__ == "__main__":
    serial, specfile = sys.argv[1], sys.argv[2]
    spec = json.load(open(specfile))
    rp = None
    if "--report" in sys.argv: rp = sys.argv[sys.argv.index("--report") + 1]
    sys.exit(run(serial, spec, rp))
