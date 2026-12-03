#!/bin/bash
# review-watchdog:HarmonyOS 审查链异步戳穿看门狗(t1 §146 根因实验驱动)
# 机制依据:REVIEW_REQUIRED+REVOKED_COMPAT 安装级状态机,shell 无命令可清,
# 唯一清除路径=UI 完成审查链——窗不可预防唯可即戳(§146 决定性实验)。
# 红线:仅作用于系统模态窗白名单两窗,窗名精确匹配才戳,零通配。
# 用法: review-watchdog.sh <serial> &——后台轮询,kill 即停
S="${1:?usage: review-watchdog.sh <serial>}"
POLL=1.0
LOG="${WATCHDOG_LOG:-/tmp/review-watchdog-$S.log}"
echo "[watchdog] start $(date +%H:%M:%S) serial=$S" >>"$LOG"
while true; do
    FG=$(adb -s "$S" shell "dumpsys window 2>/dev/null | grep mCurrentFocus" 2>/dev/null | tr -d '\r')
    case "$FG" in
        *permissioncontroller*permission*)
            # 权限审查窗:继续按钮(2560x1600 布局实证坐标)
            adb -s "$S" shell input tap 1698 1510 2>/dev/null
            echo "[watchdog] $(date +%H:%M:%S) tap 继续@permission-review" >>"$LOG"
            sleep 1.5 ;;
        *DeprecatedTargetSdkVersionDialog*)
            # targetSdk 过期警示窗:确定按钮
            adb -s "$S" shell input tap 2341 967 2>/dev/null
            echo "[watchdog] $(date +%H:%M:%S) tap 确定@deprecated-sdk" >>"$LOG"
            sleep 1.5 ;;
    esac
    sleep "$POLL"
done
