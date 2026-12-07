#!/usr/bin/env python3
"""pilotdroid doctor v0 — 后台自动化环境五体检(测量主线oracle返投产品)
五检查:授权态/进程活/白名单/蓝牙half-on/注入回声
用法: python3 doctor.py <serial> [--pkg com.gprobe] [--svc .GProbeService] [--echo]
  --echo 注入回声测试(写态!xm零写态窗口禁用)
输出: JSON结构化报告 exit0=关键项全过 exit1=有关键FAIL
已知边界: 锁屏即死(主屏径)/xm-only实证(hw梯队标定中)/halfon为启发式非判决
"""
import subprocess, sys, json, re, time

def sh(serial, cmd, timeout=8):
    try:
        r = subprocess.run(["adb", "-s", serial, "shell", cmd], capture_output=True, timeout=timeout)
        return r.stdout.decode(errors="replace").replace("\r", "").strip()
    except Exception as e:
        return f"ERR:{e}"

def check_grant(serial, pkg):
    out = sh(serial, "settings get secure enabled_accessibility_services")
    hit = pkg in out
    return {"check": "grant", "pass": hit, "evidence": out[:120] if hit else f"{pkg}不在enabled_services"}

_PKG_RE = re.compile(r"^[a-zA-Z][a-zA-Z0-9_]*(\.[a-zA-Z][a-zA-Z0-9_]*)+$")

def _valid_pkg(pkg):
    """shell拼接硬规则W3合规:pkg入shell前必须过校验层(u2shim._check_pkg同族)"""
    if not _PKG_RE.match(pkg):
        raise ValueError(f"invalid pkg token: {pkg!r}")
    return pkg

def check_proc(serial, pkg):
    out = sh(serial, "ps -A 2>/dev/null | grep " + _valid_pkg(pkg))
    hit = pkg in out and "ERR" not in out
    return {"check": "proc", "pass": hit, "evidence": (out.splitlines() or ["无进程"])[0][:100]}

def check_whitelist(serial, pkg):
    out = sh(serial, "dumpsys deviceidle 2>/dev/null", timeout=10)
    hit = pkg in out
    # 信息项非成败项:在列=省电豁免有,不在=无(后台生存依赖Doze适配)
    return {"check": "whitelist", "pass": True, "present": hit,
            "evidence": f"{pkg}{'在' if hit else '不在'}deviceidle白名单"}

def check_bt_halfon(serial):
    on = sh(serial, "settings get global bluetooth_on")
    mgr = sh(serial, "dumpsys bluetooth_manager 2>/dev/null", timeout=10)
    m = re.search(r"state: (\w+)", mgr)
    state = m.group(1) if m else "UNKNOWN"
    halfon_suspect = (on == "1" and state not in ("ON",))
    return {"check": "bt_halfon", "pass": not halfon_suspect,
            "heuristic": True, "evidence": f"bt_on={on} state={state}",
            "caveat": "启发式:扫描为空亦可因无设备在附近,判决需bonded-active消歧"}

def check_echo(serial, pkg):
    """注入回声:向控制中心「截屏」精确坐标tap后查截图数增量(写态!).
    v0简化:仅做广播可达性+服务应答检查,全回声需UI编排,标--echo才跑."""
    out = sh(serial, f"am broadcast -a com.gprobe.PING 2>&1")
    return {"check": "echo", "pass": "result" in out.lower() or "Broadcast" in out,
            "evidence": out[:100], "caveat": "v0为广播可达性非全回声;全回声见hw标定§275"}

def main():
    serial = sys.argv[1]
    pkg = "com.gprobe"
    if "--pkg" in sys.argv: pkg = sys.argv[sys.argv.index("--pkg") + 1]
    results = [
        check_grant(serial, pkg),
        check_proc(serial, pkg),
        check_whitelist(serial, pkg),
        check_bt_halfon(serial),
    ]
    if "--echo" in sys.argv:
        results.append(check_echo(serial, pkg))
    else:
        results.append({"check": "echo", "pass": True, "skipped": True,
                        "evidence": "未指定--echo(写态测试,默认跳过)"})
    crit_fail = [r["check"] for r in results if not r.get("pass", False) and not r.get("skipped")]
    report = {"serial": serial, "ts": int(time.time()), "checks": results,
              "verdict": "PASS" if not crit_fail else "FAIL", "crit_fail": crit_fail}
    print(json.dumps(report, ensure_ascii=False, indent=1))
    sys.exit(0 if not crit_fail else 1)

if __name__ == "__main__":
    main()
