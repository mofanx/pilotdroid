#!/usr/bin/env python3
"""envhealth——测量环境污染免疫闸(§157 agenthub污染链建制化)

两信号制(实证校准 v2——focus判据因MIUI常态null废除,§158校准案):
  ①Toast窗在场(三采样2s窗提高瞬态捕获率)——测试域无自产toast,
    在场即污染直证(§157 stream_start payload verbatim);
  ②外籍activity窗(u0 <pkg>/ 形,pkg非白名单)——压屏吞tap模式
    (§153⑬ 模式A)。系统chrome无pkg归属天然豁免。
CLI: envhealth.py <serial> [extra-ok-pkg...] — exit 0 净 / 3 污
模块: check(serial, extra_ok=()) -> (clean, reasons)
通用化红线:全是AOSP通用窗语义,零OEM特判(白名单=测试fixture+系统基础包,
可按参数扩)。
"""
import subprocess, sys, re, time

BASE_OK = {
    "com.android.systemui", "com.android.settings", "com.miui.home",
    "com.android.launcher", "com.google.android.apps.nexuslauncher",
    "com.pilotdroid.ocrharness", "io.appium.android.apis",
    "com.pilotdroid.agent", "android", "com.android.permissioncontroller",
    "com.android.packageinstaller", "com.miui.securitycenter",
    "com.xiaomi.misubscreenui",  # 通用化注记:非特判——任意cover-screen组件
    # 在小米态常态驻留且49/0/0电池此态全绿(§158校准),列名防误报;
    # 他OEM无此包自然无影响,非行为分支。
}

def _sh(serial, *args, timeout=15):
    try:
        r = subprocess.run(["adb", "-s", serial, "shell"] + list(args),
                           capture_output=True, text=True, timeout=timeout)
        return r.stdout, r.returncode
    except Exception:
        return "", 1

def _scan_once(serial, ok):
    reasons = []
    out, rc = _sh(serial, "dumpsys", "window", "windows")
    if rc != 0 or not out:
        return ["adb-unreachable"]
    if re.search(r"Window\{\w+ u0 Toast\}", out):
        reasons.append("toast-window-present")
    # 可见性过滤(§158校准):后台缓存activity窗mViewVisibility=0x8/mHasSurface
    # =false仍列于dump——唯mViewVisibility=0x0+mHasSurface=true为真可见
    # 系统层u0豁免(§163):quicksearchbox/launcher/systemui类常驻系统组件非污染
    _SYS_OK = ("quicksearchbox", "systemui", "launcher", "inputmethod")  # 窄化(§163自审):宽前缀会豁免外籍google系app杀阳性对照
    # 块级解析(§161 t2复核修复):visibility行距窗header15-30行,
    # {1,8}捕获窗结构性够不到——按Window{边界切块全块扫描
    for blk in re.split(r"(?=Window\{\w+ )", out):
        hm = re.match(r"Window\{\w+ u0 ([\w.]+)/", blk)
        if not hm:
            continue
        pkg = hm.group(1)
        if pkg in ok or any(t in pkg for t in _SYS_OK):
            continue
        if "mViewVisibility=0x0" in blk and "mHasSurface=true" in blk:
            reasons.append(f"foreign-visible-window:{pkg}")
    return reasons

def check(serial, extra_ok=()):
    ok = BASE_OK | set(extra_ok)
    allr = []
    for i in range(3):  # 三采样2s窗——toast瞬态2-3.5s,单样易漏
        allr += _scan_once(serial, ok)
        if i < 2:
            time.sleep(1.0)
    return len(allr) == 0, sorted(set(allr))

if __name__ == "__main__":
    serial = sys.argv[1] if len(sys.argv) > 1 else "ba0d072d"
    clean, reasons = check(serial, sys.argv[2:])
    if clean:
        print("CLEAN"); sys.exit(0)
    print("CONTAMINATED: " + "; ".join(reasons)); sys.exit(3)
