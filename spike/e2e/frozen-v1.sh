#!/bin/bash
# frozen-v1 冻果钉可考入口(§101 重建:invocation 失传编制断点修复)
# 用法: bash spike/e2e/frozen-v1.sh <serial> —— 11 题自制闭环 benchmark,rc=0 全绿
# 注意:SERIAL 走 env var 非 argv(argv 位置参是任务名过滤器,误传序列号=零题空跑 ZeroDivision)
# argv 护栏(nit 收编):序列号缺失/错位/设备不在线 → 响亮 FAIL,
# 防 rc=127/ZeroDivision 族空转(§101 编制断点教训)

# 串行互斥自持锁(nit 根治):本套件运行期持有 suite.lock,
# 他套件闸以 flock 探针检测(替代 pgrep -f 假阳性族,§102)
exec 9>/tmp/pilotdroid-suite.lock
if ! flock -n 9 2>/dev/null; then
    echo "FATAL: 另一设备套件在跑(suite.lock 被持)——严格串行纪律" >&2
    exit 2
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
