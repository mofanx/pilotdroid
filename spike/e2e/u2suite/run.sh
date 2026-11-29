#!/usr/bin/env bash
# Verbatim upstream uiautomator2 mobile_tests against u2shim.
# Prereqs: `pilotdroid-cli -s $PILOTDROID_SERIAL setup` (agent +
# forwards), ApiDemos installed (`pm install --bypass-low-target-sdk-
# block` on API34+, tap through the MIUI ReviewPermissionsActivity gate
# once — see ../RESULTS-M17-u2suite.md §4-E2).
set -e
cd "$(dirname "$0")"
# Device-state preamble (forensics: RESULTS-M17 §8 — a dozing device /
# expanded NotificationShade empties the a11y tree and masquerades as
# test failures). Wake + collapse the shade; conftest's
# _device_fixture_guard then fails fast if the fixture is still broken.
SERIAL="${PILOTDROID_SERIAL:-ba0d072d}"

# --- 前置态断言闸(级联事故三度建制化·套件侧)-------------------------
# 三度级联同一根因:套件与 verify-agent 并发互踩+设备态不达标时
# 失败级联 masquerade 为产品缺陷。fail-fast 三道:
#   1. 无并发设备套件在跑(verify-agent/install-smoke/fixture-doctor)
#   2. 设备在线(adb state == device)
#   3. 屏幕唤醒态可恢复(dumpsys power 可读)
if pgrep -f "verify-agent\.sh|install-smoke\.sh|fixture-doctor\.sh" >/dev/null 2>&1; then
    echo "FATAL: 另一设备套件在跑(verify-agent/install-smoke/fixture-doctor)" \
        "——级联互踩三度事故同一根因,严格串行(ledger §60/61/63+PUBLISH.md)" >&2
    pgrep -fa "verify-agent\.sh|install-smoke\.sh|fixture-doctor\.sh" >&2 || true
    exit 2
fi
state="$(adb -s "$SERIAL" get-state 2>/dev/null || echo missing)"
if [ "$state" != "device" ]; then
    echo "FATAL: 设备 $SERIAL 不在线(state=$state)——套件前置态不满足,fail-fast 不跑冤枉路" >&2
    exit 2
fi
if ! adb -s "$SERIAL" shell dumpsys power 2>/dev/null | grep -q "mWakefulness="; then
    echo "FATAL: 设备 $SERIAL power 态不可读——前置态断言失败" >&2
    exit 2
fi
adb -s "$SERIAL" shell input keyevent KEYCODE_WAKEUP >/dev/null 2>&1 || true
adb -s "$SERIAL" shell cmd statusbar collapse >/dev/null 2>&1 || true
adb -s "$SERIAL" shell svc power stayon true >/dev/null 2>&1 || true
PYTHONPATH=. exec python3 -m pytest suite -v --timeout "${U2TEST_TIMEOUT:-120}" "$@"
