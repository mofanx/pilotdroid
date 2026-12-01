#!/bin/bash
# frozen-v1 冻果钉可考入口(§101 重建:invocation 失传编制断点修复)
# 用法: bash spike/e2e/frozen-v1.sh <serial> —— 11 题自制闭环 benchmark,rc=0 全绿
# 注意:SERIAL 走 env var 非 argv(argv 位置参是任务名过滤器,误传序列号=零题空跑 ZeroDivision)
cd "$(dirname "$0")/agent-loop"
PILOTDROID_SERIAL="$1" python3 benchmark.py
