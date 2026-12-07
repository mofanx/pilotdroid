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
        cmd = f"am broadcast -a com.gprobe.TAP --ei did 0 --ef x {act['x']} --ef y {act['y']} --ei dur 60"
        out, rc = sh(serial, cmd)
        return {"kind": kind, "x": act["x"], "y": act["y"], "rc": rc}
    if kind == "wait":
        time.sleep(act.get("sec", 1.5))
        return {"kind": kind}
    return {"kind": kind, "err": "unknown act type"}

def oracle_verify(serial, oracle):
    out, rc = sh(serial, oracle["cmd"])
    expect = oracle["expect"]
    hit = bool(re.search(expect, out))
    return {"cmd": oracle["cmd"], "expect": expect, "actual": out[:200],
            "pass": hit, "what": oracle.get("what", oracle["cmd"])}

def run(serial, spec, report_path=None):
    report = {"serial": serial, "task": spec["name"], "ts": int(time.time()), "steps": []}
    allpass = True
    for i, step in enumerate(spec["steps"]):
        entry = {"i": i, "act": act_step(serial, step["act"])}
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
