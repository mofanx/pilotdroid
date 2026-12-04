#!/bin/bash
# review-watchdog:HarmonyOS 审查链异步戳穿看门狗(t1 §146 根因实验驱动)
# 机制依据:REVIEW_REQUIRED+REVOKED_COMPAT 安装级状态机,shell 无命令可清,
# 唯一清除路径=UI 完成审查链——窗不可预防唯可即戳(§146 决定性实验)。
# 红线:仅作用于系统模态窗白名单两窗,精确类名匹配才戳,零通配。
# §149 P0:glob 由 *permissioncontroller*permission* 收窄为精确类名——
# 旧 glob 匹配该包全部窗(包名自带permission),GrantPermissionsActivity
# 运行时授权窗盲戳=静默自动授权任意app权限,误伤向量闭合。
# 用法: review-watchdog.sh <serial> &——后台轮询,kill 即停
S="${1:?usage: review-watchdog.sh <serial>}"
exec 9>&- 2>/dev/null
# 分辨率闸(§149):盲戳坐标系华为2560x1600布局标定——他机型审查窗
# 布局未标定,盲戳=野手势。不匹配则全程只观测不动作(日志见证)。
# 帧标定闸(§149 三咬修正):screencap 实测帧=输入坐标帧——
# 竖屏1600x2560自然向/旋转态坑(wm size报自然向,screencap报实时帧),
# 帧不等于标定2560x1600则全程只观测。startup单发成本~1s。
FRAME=$(adb -s "$S" exec-out screencap -p 2>/dev/null | python3 -c "
import sys, struct
d = sys.stdin.buffer.read(26)
print('%dx%d' % struct.unpack('>II', d[16:24])) if len(d)>=24 else None" 2>/dev/null)
CALIBRATED="2560x1600"
if [ "$FRAME" != "$CALIBRATED" ]; then
    echo "[watchdog] SKIP-TAP 帧 $FRAME != 标定 $CALIBRATED(旋转/机型不符)——观测模式" >>"${WATCHDOG_LOG:-/tmp/review-watchdog-$S.log}"
fi
WM_SIZE="$FRAME"
POLL=1.0
LOG="${WATCHDOG_LOG:-/tmp/review-watchdog-$S.log}"
echo "[watchdog] start $(date +%H:%M:%S) serial=$S" >>"$LOG"
while true; do
    # 自终结(§149 exec-trap破绽修):run.sh以exec pytest收尾trap永不火。
    # 锁探活:首探held=套件伴随模式(armed)——锁释即随葬;
    # 首探free=standalone手工模式——不自尽(手工验证流程语义保留)。
    export _WLPATH="/tmp/pilotdroid-suite-$(echo "$S" | tr ':./' '___').lock"
    LOCKPROBE="import fcntl, os, sys
fd = os.open(os.environ.get('_WLPATH','/tmp/pilotdroid-suite-unknown.lock'), os.O_RDWR)
try:
    fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB); sys.exit(0)
except OSError: sys.exit(1)"
    if [ -z "$_ARMED" ]; then
        if python3 -c "$LOCKPROBE" 2>/dev/null; then _ARMED=standalone; else _ARMED=yes; fi
        echo "[watchdog] mode=$_ARMED" >>"$LOG"
    elif [ "$_ARMED" = yes ] && python3 -c "$LOCKPROBE" 2>/dev/null; then
        echo "[watchdog] $(date +%H:%M:%S) suite.lock 已释——随葬退出" >>"$LOG"
        exit 0
    fi
    FG=$(adb -s "$S" shell "dumpsys window 2>/dev/null | grep mCurrentFocus" 2>/dev/null | tr -d '\r')
    case "$FG" in
        *ReviewPermissionsActivity*)
            # 权限审查窗:继续按钮(2560x1600 布局实证坐标)
            [ "$WM_SIZE" = "$CALIBRATED" ] && adb -s "$S" shell input tap 1698 1510 2>/dev/null
            echo "[watchdog] $(date +%H:%M:%S) tap 继续@permission-review focus=[$FG]" >>"$LOG"
            sleep 1.5 ;;
        *DeprecatedTargetSdkVersionDialog*)
            # targetSdk 过期警示窗:确定按钮
            [ "$WM_SIZE" = "$CALIBRATED" ] && adb -s "$S" shell input tap 2341 967 2>/dev/null
            echo "[watchdog] $(date +%H:%M:%S) tap 确定@deprecated-sdk focus=[$FG]" >>"$LOG"
            sleep 1.5 ;;
    esac
    sleep "$POLL"
done
