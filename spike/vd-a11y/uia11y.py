#!/usr/bin/env python3
"""uia11y — spike级语义驱动器:gprobe DUMP感知+TAP注入闭环(§230 recipe落地)
用法: python3 uia11y.py <serial> tap-text <文本子串> [--timeout 8]
      python3 uia11y.py <serial> dump
      python3 uia11y.py <serial> tap <x> <y>
      python3 uia11y.py <serial> swipe <x1> <y1> <x2> <y2> [dur]
退出码: 0=命中执行, 2=未找到节点, 1=错误
"""
import subprocess, sys, re, time

def sh(serial, cmd, timeout=10):
    return subprocess.run(["adb", "-s", serial, "shell", cmd], capture_output=True, text=True, timeout=timeout).stdout.replace("\r", "")

def logcat(serial, args, timeout=8):
    return subprocess.run(["adb", "-s", serial, "logcat"] + args, capture_output=True, text=True, timeout=timeout).stdout.replace("\r", "")

def dump(serial, settle=1.2):
    logcat(serial, ["-c"])
    sh(serial, "am broadcast -a com.gprobe.DUMP >/dev/null 2>&1")
    time.sleep(settle)
    out = logcat(serial, ["-d", "-s", "GPROBE:I"])
    nodes = []
    for line in out.splitlines():
        m = re.search(r"NODE\|t=(.*?)\|d=(.*?)\|c=(.*?)\|b=(\d+),(\d+),(\d+),(\d+)\|k=(\d)(?:\|ckd=(\d))?", line)
        if m:
            t, d, c, l, tp, r, b, k, ckd = m.groups()
            cx, cy = (int(l) + int(r)) // 2, (int(tp) + int(b)) // 2
            nodes.append({"text": t, "desc": d, "cls": c, "cx": cx, "cy": cy,
                          "bounds": (int(l), int(tp), int(r), int(b)), "clickable": k == "1", "checked": ckd == "1"})
    endm = re.search(r"DUMP-END n=(\d+)", out)
    pkgm = re.search(r"DUMP-ROOT pkg=(\S+)", out)
    pkg = pkgm.group(1) if pkgm else None
    return nodes, (int(endm.group(1)) if endm else -1), pkg

def tap(serial, x, y, dur=60):
    sh(serial, f"am broadcast -a com.gprobe.TAP --ei did 0 --ef x {x} --ef y {y} --ei dur {dur} >/dev/null 2>&1")

def swipe(serial, x1, y1, x2, y2, dur=300):
    sh(serial, f"am broadcast -a com.gprobe.SWIPE --ei did 0 --ef x {x1} --ef y {y1} --ef x2 {x2} --ef y2 {y2} --ei dur {dur} >/dev/null 2>&1")

def find_node(nodes, needle):
    # 型态容忍(nit返修§233):接受nodes列表或dump()返回的(nodes,total)tuple
    if isinstance(nodes, tuple):
        nodes = nodes[0]
    # 优先clickable祖先直接命中:先精确再子串,先text后desc
    for pool in (lambda n: needle == n["text"], lambda n: needle in n["text"],
                 lambda n: needle in n["desc"]):
        for n in nodes:
            if pool(n):
                return n
    return None

def tap_text(serial, needle, timeout=8):
    deadline = time.time() + timeout
    while time.time() < deadline:
        nodes, total, _pkg = dump(serial)
        n = find_node(nodes, needle)
        if n:
            tap(serial, n["cx"], n["cy"])
            print(f"TAP-TEXT '{needle}' @({n['cx']},{n['cy']}) cls={n['cls']} ck={n['clickable']} nodes={total}")
            return 0
        time.sleep(0.8)
    print(f"MISS '{needle}'", file=sys.stderr)
    return 2

def fg_pkg(serial):
    out = sh(serial, "dumpsys activity activities 2>/dev/null | grep ResumedActivity")
    m = re.search(r"ResumedActivity[^\n]*?\s([a-z0-9_.]+)/", out)
    return m.group(1) if m else None

def consistency_check(serial):
    """一致性闸(§235):节点树包名≠前台包名→(False, tree_pkg, fg)——
    keyguard压屏/通知shade粘连时getRootInActiveWindow静默错位的机器防线"""
    nodes, total, tpkg = dump(serial)
    fg = fg_pkg(serial)
    ok = (tpkg is not None and fg is not None and tpkg == fg)
    return ok, tpkg, fg, nodes, total

def tap_text_gated(serial, needle, timeout=8):
    """一致性闸版tap_text:错位即中止返回3,不误触锁屏/shade"""
    deadline = time.time() + timeout
    while time.time() < deadline:
        ok, tpkg, fg, nodes, total = consistency_check(serial)
        if not ok:
            print(f"GATE-ABORT tree_pkg={tpkg} fg={fg} — 节点树/前台错位,拒绝操作", file=sys.stderr)
            return 3
        n = find_node(nodes, needle)
        if n:
            tap(serial, n["cx"], n["cy"])
            print(f"TAP-TEXT '{needle}' @({n['cx']},{n['cy']}) cls={n['cls']} nodes={total}")
            return 0
        time.sleep(0.8)
    print(f"MISS '{needle}'", file=sys.stderr)
    return 2

if __name__ == "__main__":
    serial, cmd = sys.argv[1], sys.argv[2]
    if cmd == "dump":
        nodes, total, _pkg = dump(serial)
        for n in nodes:
            print(f"[{n['cx']},{n['cy']}] {'CK' if n['clickable'] else '  '}{'[v]' if n.get('checked') else '   '} {n['cls']}: {n['text'] or n['desc']}")
        print(f"--- total={total}", file=sys.stderr)
    elif cmd == "tap":
        tap(serial, sys.argv[3], sys.argv[4]); print(f"TAP @{sys.argv[3]},{sys.argv[4]}")
    elif cmd == "swipe":
        a = sys.argv[3:7]; dur = sys.argv[7] if len(sys.argv) > 7 else 300
        swipe(serial, *a, dur); print(f"SWIPE {a}")
    elif cmd == "tap-text":
        sys.exit(tap_text(serial, sys.argv[3]))
    elif cmd == "tap-text-gated":
        sys.exit(tap_text_gated(serial, sys.argv[3]))
    elif cmd == "gate":
        ok, tpkg, fg, nodes, total = consistency_check(serial)
        print(f"tree_pkg={tpkg} fg={fg} consistent={ok} nodes={total}")
        sys.exit(0 if ok else 3)
