#!/bin/bash
# inject-companion.sh — 注入器伴随发射器(仓库建制,n4起自动续期携带;§345 gap修复)
# 用法: inject-companion.sh <label> <serial> <startHH:MM> <watch_log> <rounds_csv> [interval]
# copy-on-arm与ignite-night.sh同构:self-copy /tmp执行,原文件编辑免疫
LABEL="${1:?}"; SER="${2:?}"; START="${3:?HH:MM}"; WATCH="${4:?}"; ROUNDS_CSV="${5:?4,8,12}"; IV="${6:-1500}"
REPO=/home/yan/.openclaw/workspace-devin/pilotdroid
PIDF=/tmp/inject-${LABEL}.pid; LOGF=/tmp/inject-${LABEL}.log
if [ -z "$PD_ARMED_COPY" ]; then
  CPY=/tmp/inject-armed-${LABEL}.sh
  cp "$0" "$CPY"
  PD_ARMED_COPY=1 exec bash "$CPY" "$@"
fi
echo $$ > "$PIDF"
TARGET=$(date -d "$START" +%s 2>/dev/null); NOW=$(date +%s)
[ -z "$TARGET" ] && { echo "$(date +%s) ABORT:时刻参数$START无法解析" >> "$LOGF"; exit 1; }
[ "$TARGET" -le "$NOW" ] && TARGET=$(date -d "tomorrow $START" +%s)
SLEEP=$(( TARGET - NOW ))
echo "$(date +%s) inject-${LABEL}挂轨:睡眠${SLEEP}s至${START} owner=auto-renewal ser=$SER rounds=$ROUNDS_CSV" >> "$LOGF"
sleep "$SLEEP"
cd "$REPO/spike/doctor" || exit 1
PD_INJECT_LOG=/tmp/inject-noise-${LABEL}.log nohup bash inject-power-noise.sh "$SER" "$WATCH" "$IV" "$ROUNDS_CSV" >/dev/null 2>&1 &
echo "$(date +%s) INJECTOR-STARTED pid=$! rounds=$ROUNDS_CSV watch=$WATCH" >> "$LOGF"
rm -f "$PIDF"
