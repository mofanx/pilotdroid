#!/bin/bash
# actwatch——harness v4陷阱侦测器:轮询topResumedActivity的component字段落distinct清单
# 用法: actwatch.sh <serial> <outfile>  (后台跑,kill终止)
S=$1; OUT=$2
: > "$OUT"
while true; do
  act=$(timeout 4 adb -s "$S" shell 'dumpsys activity activities 2>/dev/null | grep -m1 topResumedActivity' 2>/dev/null | tr -d '\r' | grep -oE '[a-zA-Z0-9_.]+/[.a-zA-Z0-9_]+' | head -1)
  [ -n "$act" ] && ! grep -qF "$act" "$OUT" 2>/dev/null && echo "$act" >> "$OUT"
  sleep 2
done
