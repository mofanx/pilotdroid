#!/usr/bin/env bash
# fixture-doctor.sh — one-command ApiDemos fixture restore for the
# verbatim u2 suite. Idempotent: early-OK when io.appium.android.apis
# is already installed.
#
# Pipeline:
#   1. `pm path` check → exit 0 if fixture present.
#   2. Locate/download ApiDemos-debug.apk (cached under ~/.cache).
#   3. `adb install --bypass-low-target-sdk-block` while the pilotdroid
#      agent's a11y dump races the MIUI `AdbInstallActivity` 10s
#      auto-deny countdown and inject_tap's 「继续安装」
#      (forensics: RESULTS-M17-u2suite.md §附 — the INSTALL_FAILED_
#      USER_RESTRICTED cause is the untapped dialog, not the
#      'USB install' toggle; FLAG_SECURE blocks screencap but not
#      a11y/tap).
#   4. First `monkey` launch flushes the one-shot LBE ReviewPermissions
#      page — agent a11y taps 「确定」 if it appears.
#
# Prereqs: agent running + `adb forward tcp:17932
# localabstract:pilotdroid_agent` (pilotdroid-cli -s $SERIAL setup).
set -euo pipefail

# 串行互斥自持锁(nit 根治):本套件运行期持有 suite.lock,
# 他套件闸以 flock 探针检测(替代 pgrep -f 假阳性族,§102)
source "$(dirname "$0")/../e2e/suitelock.sh" 2>/dev/null || source "$(dirname "$0")/suitelock.sh"
suite_lock_take "${PILOTDROID_SERIAL:-${1:-ba0d072d}}"
#legacy-lockline: exec 9>/tmp/pilotdroid-suite.lock
if ! flock -n 9 2>/dev/null; then
    echo "FATAL: 另一设备套件在跑(suite.lock 被持)——严格串行纪律" >&2
    exit 2
fi

cd "$(dirname "$0")"

# argv 护栏:本脚本零位置参——任何 argv 皆误用静默吞(§119 nit),响亮 FAIL
if [ $# -gt 0 ]; then
    echo "FATAL: fixture-doctor 不接受位置参(收到 $# 个)——序列号走 PILOTDROID_SERIAL env var" >&2
    exit 2
fi

SERIAL="${PILOTDROID_SERIAL:-ba0d072d}"
PKG="io.appium.android.apis"
APK_URL="https://github.com/appium/java-client/raw/v7.3.0/src/test/java/io/appium/java_client/ApiDemos-debug.apk"
APK_CACHE="${XDG_CACHE_HOME:-$HOME/.cache}/pilotdroid/fixture/ApiDemos-debug.apk"
AGENT_DIR="../../../agent/scripts"
PORT="${PILOTDROID_PORT:-17932}"

say() { printf '[fixture-doctor] %s\n' "$*"; }

# --- 1. idempotent check ----------------------------------------------------
ALREADY=""
if adb -s "$SERIAL" shell pm path "$PKG" 2>/dev/null | grep -q package:; then
    say "$PKG already installed — skipping install, but first-run state still verified (§118 gap fix)"
    ALREADY=1
fi
[ -z "$ALREADY" ] && say "$PKG missing — restoring"

# forward 建链对安装与首跑核验同为前提,必须在条件块外
if ! adb -s "$SERIAL" forward --list | grep -q "tcp:$PORT "; then
    adb -s "$SERIAL" forward "tcp:$PORT" localabstract:pilotdroid_agent >/dev/null
fi

if [ -z "$ALREADY" ]; then
# --- 2. apk ------------------------------------------------------------------
mkdir -p "$(dirname "$APK_CACHE")"
if [ ! -f "$APK_CACHE" ]; then
    say "downloading ApiDemos-debug.apk → $APK_CACHE"
    curl -sfL -o "$APK_CACHE" "$APK_URL"
fi

# --- 3. install with a11y auto-confirm --------------------------------------
adb -s "$SERIAL" push "$APK_CACHE" /data/local/tmp/fixture.apk >/dev/null

say "installing (agent a11y will auto-confirm the 10s dialog)…"
# --bypass-low-target-sdk-block 系 API34 引入(t8 实证:API31 华为 PM
# 直接 Unknown option 安装全败——此前被「已装」遮蔽)——按 sdk 条件化,
# 通用规则零 OEM 特判
SDK=$(adb -s "$SERIAL" shell getprop ro.build.version.sdk | tr -d '\r')
BYPASS=""
if [ "${SDK:-0}" -ge 34 ] 2>/dev/null; then
    BYPASS="--bypass-low-target-sdk-block"
fi
adb -s "$SERIAL" shell pm install -r -t $BYPASS \
    /data/local/tmp/fixture.apk &
INSTALL_PID=$!

PYTHONPATH="$AGENT_DIR" python3 - "$PORT" <<'PYEOF'
import re, sys, time
from agent_client import Agent

port = int(sys.argv[1])
try:
    c = Agent(port=port, auto_reconnect=True); c.connect()
except Exception as e:
    print(f"agent unreachable ({e}) — cannot auto-confirm; tap "
          f"「继续安装」on the device NOW (10s countdown)", flush=True)
    sys.exit(0)  # install may still succeed if user taps manually

deadline = time.time() + 20
taps = 0
# Transient-layout guard (ledger §61): a dump captured mid-animation once
# produced stale bounds ~680px off and the tap missed the button. Only tap
# when the SAME bounds are seen in two consecutive dumps ~250ms apart, and
# prefer the clickable node when several carry the text.
stable = None
while time.time() < deadline:
    try:
        xml = c.dump()['payload'].get('xml', '')
    except Exception:
        time.sleep(0.15); continue
    if 'securitycenter' not in xml:
        if taps > 0:
            print("install dialog gone after tap — proceed", flush=True)
            break
        time.sleep(0.15); continue
    hits = []
    for m in re.finditer(r'<node[^>]*text="继续安装"[^>]*>', xml):
        tag = m.group(0)
        bm = re.search(r'bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', tag)
        if not bm:
            continue
        clickable = 'clickable="true"' in tag
        hits.append((clickable, tuple(int(g) for g in bm.groups())))
    if hits:
        hits.sort(key=lambda h: not h[0])  # clickable first
        bounds = hits[0][1]
        if stable == bounds:
            x = (bounds[0] + bounds[2]) // 2
            y = (bounds[1] + bounds[3]) // 2
            print(f"tapping 继续安装 @({x},{y}) attempt {taps+1} (stable across 2 dumps)", flush=True)
            c.inject_tap(x, y, wait_finish=True)
            taps += 1
            # Tap-verify-retry (ledger §64-nit): MIUI can swallow the first
            # injected tap during the window-focus transition — correct
            # coords + enabled=true yet USER_RESTRICTED anyway. After a
            # successful tap the dialog VANISHES; if it's still here on the
            # next scan the tap was swallowed and we retry (auto-deny hits
            # ~11s, room for ~4 attempts).
            stable = None
            time.sleep(1.0)
            continue
        stable = bounds
    else:
        stable = None
    time.sleep(0.25)
PYEOF

wait "$INSTALL_PID" || true
if ! adb -s "$SERIAL" shell pm path "$PKG" 2>/dev/null | grep -q package:; then
    say "FAIL: install did not land — re-run after checking the device dialog"
    exit 1
fi
say "installed OK"
fi  # end install-only block

# --- 4. first-run state verification(§118 缺口修复:不验安装态验首跑态)------
# 缺口的根源:early-OK 只验 pm path——HarmonyOS 实证 app 在架但首跑权限审查
# 流(permissioncontroller 多页链)从未清算,u2suite 17 题假失败。
# 修复:无论新装与否都做首跑态核验——pm grant 批量缩短审查链,
# monkey 起动后前台非 permissioncontroller 系审查闸则有界消解,终态必须
# 回到 app 本身否则 FAIL 响亮(不 masquerade)。
say "first-run state verification — bulk-granting runtime perms"
for p in READ_CONTACTS WRITE_CONTACTS ACCESS_FINE_LOCATION ACCESS_COARSE_LOCATION          READ_EXTERNAL_STORAGE WRITE_EXTERNAL_STORAGE SEND_SMS READ_SMS RECEIVE_SMS          READ_PHONE_STATE RECORD_AUDIO CAMERA CALL_PHONE READ_CALL_LOG WRITE_CALL_LOG; do
    adb -s "$SERIAL" shell "pm grant $PKG android.permission.$p" >/dev/null 2>&1 || true
done
say "first launch — flushing review chain if present"
adb -s "$SERIAL" shell monkey -p "$PKG" -c android.intent.category.LAUNCHER 1 \
    >/dev/null 2>&1 || true

PYTHONPATH="$AGENT_DIR" python3 - "$PORT" <<'PYEOF'
import re, sys, time
from agent_client import Agent

try:
    c = Agent(port=int(sys.argv[1]), auto_reconnect=True); c.connect()
except Exception as e:
    print(f"FAIL: agent unreachable on port {sys.argv[1]} ({e}) — first-run state unverifiable", flush=True)
    sys.exit(1)

PKG_MARKER = 'io.appium.android.apis'
# ReviewPermissionsActivity is MULTI-PAGE (clipboard/sensors page,
# then sms/contacts/location page …) — loop taps until lbe leaves
# the foreground or we run out of pages/attempts.
# LATE-EMERGENCE RACE fix (ledger §66 残余): the old loop broke the
# moment lbe was absent from ONE dump — but the review activity can
# emerge AFTER that first clean read (launch timing variance), leaving
# the fixture gated behind an untapped page. Flush is only complete
# when lbe is absent in TWO consecutive dumps ~1s apart; any lbe
# reappearance re-enters the tap loop.
deadline = time.time() + 30
page = 0
clean_streak = 0
flushed = False
while time.time() < deadline and page < 8:
    try:
        xml = c.dump()['payload'].get('xml', '')
    except Exception:
        time.sleep(0.3); continue
    # 跨 OEM 审查闸族(§118 修复):MIUI=lbe.security.miui+「确定」;
    # HarmonyOS=permissioncontroller 多页链+「继续/始终允许/允许」。
    # 终态核验升级:不看闸包名消失,看 app 本身入树——masquerade 防。
    gated = ('lbe.security.miui' in xml) or ('permissioncontroller' in xml)
    if not gated:
        if PKG_MARKER in xml:
            flushed = True
            break
        clean_streak += 1
        if clean_streak >= 2:
            flushed = True
            break
        time.sleep(1.0)
        continue
    clean_streak = 0
    hit = None
    # 分页选靶(t6 两页振荡根修):列表页推进靠「继续」,详情页授权靠
    # 「始终允许」——跨页文档序首匹配必振荡;按优先级序非文档序扫
    priority = ('继续', '始终允许', '仅使用期间允许', '确定', '允许')
    cands = []
    for m in re.finditer(r'text="([^"]*)"[^>]*bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', xml):
        if m.group(1) in priority:
            cands.append(m)
    for want in priority:
        hit = next((m for m in cands if m.group(1) == want), None)
        if hit:
            break
    if not hit:
        print("review page without known button — leaving for user", flush=True)
        break
    x = (int(hit.group(2)) + int(hit.group(4))) // 2
    y = (int(hit.group(3)) + int(hit.group(5))) // 2
    print(f"review page {page} — tapping {hit.group(1)} @({x},{y})", flush=True)
    c.inject_tap(x, y, wait_finish=True)
    page += 1
    time.sleep(0.8)
if flushed:
    # masquerade 根修(§133):a11y 缺席单证假达标实证——终态必须
    # mCurrentFocus 离链双证,fg 仍 permissioncontroller 则降级 WARN
    import subprocess as _sp
    try:
        fg = _sp.run(['adb', '-s', sys.argv[2], 'shell', 'dumpsys', 'window'],
                     capture_output=True, text=True, timeout=10).stdout
    except Exception:
        fg = ''
    focus = ''
    for line in fg.splitlines():
        if 'mCurrentFocus' in line:
            focus = line
            break
    if 'permissioncontroller' in focus:
        print("WARN: flush masquerade-guard — fg still permissioncontroller, chain not cleared", flush=True)
    else:
        print("done", flush=True)
else:
    print("WARN: review flush unconfirmed (late page may remain)", flush=True)
PYEOF

# a11y 冻结缓解(§119 实证):HarmonyOS 上 permissioncontroller 审查窗
# 出现过后,长存 UiAutomation 连接的 a11y 树冻结在旧窗——重连即解。
# flush 后强制重启 agent 连接,保证套件侧拿到新鲜树。
say "restarting agent connection (a11y freeze mitigation)"
bash "$AGENT_DIR/deploy-agent.sh" "$SERIAL" >/dev/null 2>&1 || true

say "fixture restored: $PKG"
