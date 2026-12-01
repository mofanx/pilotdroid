#!/usr/bin/env bash
# Verbatim upstream uiautomator2 mobile_tests against u2shim.
# Prereqs: `pilotdroid-cli -s $PILOTDROID_SERIAL setup` (agent +
# forwards), ApiDemos installed (`pm install --bypass-low-target-sdk-
# block` on API34+, tap through the MIUI ReviewPermissionsActivity gate
# once — see ../RESULTS-M17-u2suite.md §4-E2).
set -e

# 串行互斥自持锁(nit 根治):本套件运行期持有 suite.lock,
# 他套件闸以 flock 探针检测(替代 pgrep -f 假阳性族,§102)
exec 9>/tmp/pilotdroid-suite.lock
if ! flock -n 9 2>/dev/null; then
    echo "FATAL: 另一设备套件在跑(suite.lock 被持)——严格串行纪律" >&2
    exit 2
fi

cd "$(dirname "$0")"
# argv 护栏(nit 收编):本脚本序列号走 PILOTDROID_SERIAL env var——
# 位置参会被 pytest 当路径(rc=4 族,§102 复核者亲踩),存在即误用响亮 FAIL
# argv 陷阱护栏(nit 收编):位置参透传 pytest 为正当用法,但序列号
# 误入位参会被当测试路径(rc=4 族,§102 复核者亲踩)——精确判别:
# 任一位置参逐字命中 adb devices 在线序列号即误用,响亮 FAIL
for a in "$@"; do
    if adb devices 2>/dev/null | grep -q "^$a	device"; then
        echo "FATAL: 位置参 $a 是在线设备序列号——序列号须走 PILOTDROID_SERIAL env var,位参会被 pytest 当路径" >&2
        exit 2
    fi
done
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
# 串行闸=顶部自持锁(fd9)统一 enforcement——探针块已并入,防自锁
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
