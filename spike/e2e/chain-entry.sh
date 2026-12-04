#!/bin/bash
# chain-entry.sh —— 电池链入口非空断言闸(§149,真空跑防第三次)
# 教训谱系:v0.16.0发件链空跑+t6 awdrive vacuous rc=0(0字节日志)——
# 「名义完成实未执行」陷阱。凡链式电池拼接入口,必经此闸:
#   用法: chain-entry.sh <log-file> <evidence-regex> <cmd...>
#   行为: 执行cmd落盘log,断言①log非空 ②evidence-regex命中≥1行,
#         任一不达即FATAL响亮rc=3,防静默空跑混入电池证据链。
#   例: chain-entry.sh /tmp/u2.log "passed|failed" bash run.sh
LOG="$1"; PATTERN="$2"; shift 2
"$@" >"$LOG" 2>&1
rc=$?
if [ ! -s "$LOG" ]; then
    echo "FATAL: 链入口空跑——$LOG 0字节(cmd: $*),证据链拒绝收录" >&2
    exit 3
fi
if ! grep -qE "$PATTERN" "$LOG"; then
    echo "FATAL: 链入口证据缺席——$LOG 无 /$PATTERN/ 命中(cmd: $*),疑vacuous run" >&2
    exit 3
fi
exit $rc
