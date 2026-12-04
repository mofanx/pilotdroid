#!/bin/bash
# frozen-v1 冻果钉可考入口(§101 重建:invocation 失传编制断点修复)
# 用法: bash spike/e2e/frozen-v1.sh <serial> —— 11 题自制闭环 benchmark,rc=0 全绿
# 注意:SERIAL 走 env var 非 argv(argv 位置参是任务名过滤器,误传序列号=零题空跑 ZeroDivision)
# argv 护栏(nit 收编):序列号缺失/错位/设备不在线 → 响亮 FAIL,
# 防 rc=127/ZeroDivision 族空转(§101 编制断点教训)

# 看门狗自启停(§149 建制化收口):审查链即戳防御随套件生命期,
# 分辨率闸自护非华为机型只观测——止血不再依赖操作者手工伴随。
_WD_SERIAL="${PILOTDROID_SERIAL:-${1:-}}"
# 串行互斥per-serial分锁(§158):同机响亮拒绝,跨机并行合法——
# 全局锁过度保守致电池墙钟串行化,adb server并发跨机本设计内。
source "$(dirname "$0")/suitelock.sh"
suite_lock_take "${_WD_SERIAL:-unknown}"
case "$_WD_SERIAL" in
    emulator*|*.*|"") ;;  # emulator/adb-over-net/空——跳过
    *)
        bash "$(dirname "$0")/review-watchdog.sh" "$_WD_SERIAL" 9>&- >/dev/null 2>&1 &
        _WD_PID=$!
        trap 'kill $_WD_PID 2>/dev/null' EXIT
        ;;
esac

# 环境污染免疫闸(§157/158):外来toast/可见窗在场则拒跑——污染态测量无意义
if [ -n "$_WD_SERIAL" ]; then
    _EH=$(python3 "$(dirname "$0")/envhealth.py" "$_WD_SERIAL" 2>&1)
    if [ $? -eq 3 ]; then
        echo "QUARANTINE: env-contaminated — $_EH" >&2
        exit 3
    fi
fi

if [ -z "$1" ]; then
    echo "FATAL: 用法 bash frozen-v1.sh <serial>——序列号缺失(序列号经 env var 传递,argv 仅本脚本消费)" >&2
    exit 2
fi
if ! adb devices 2>/dev/null | grep -q "^$1	device"; then
    echo "FATAL: 设备 $1 不在 adb devices 在线列表——拒绝零题空跑" >&2
    exit 2
fi
cd "$(dirname "$0")/agent-loop"
PILOTDROID_SERIAL="$1" python3 benchmark.py
