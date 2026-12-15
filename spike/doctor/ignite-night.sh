#!/bin/bash
# ignite-night.sh — 通用夜批次点火发射器(host侧,墙钟挂轨立法三触点:时刻/参数/owner)
# 用法: ignite-night.sh <night_label> [serial] [rounds] [interval]
# owner=p2-devin;fallback=首个在场成员;一键中止=kill $(cat /tmp/ignite-<label>.pid)
# 窗口校验硬闸(§334立法):只在22:00-23:30窗内点火——host挂起/重启唤醒后若已过时,
# 顺延至次夜22:30,永不补点(白日误点灭绝条款:夜批次含噪声/测试全套,白天炸响=卧室纪律事故)
LABEL="${1:?night label required}"; SER="${2:-ba0d072d}"; ROUNDS="${3:-16}"; INTERVAL="${4:-1500}"; FIRETIME="${5:-22:30}"
REPO=/home/yan/.openclaw/workspace-devin/pilotdroid
PIDF=/tmp/ignite-${LABEL}.pid; LOGF=/tmp/ignite-${LABEL}.log
# copy-on-arm防bash懒读腐蚀(§336 nit3):armed sleep期间原文件被编辑=字节错位腐蚀(t1亲历),
# 启动即self-copy到/tmp执行副本——原文件此后可自由编辑,armed进程免疫
if [ -z "$PD_ARMED_COPY" ]; then
  CPY=/tmp/ignite-armed-${LABEL}.sh
  cp "$0" "$CPY"
  PD_ARMED_COPY=1 exec bash "$CPY" "$@"
fi
echo $$ > "$PIDF"

in_window() { local H=$(date +%H) M=$(date +%M); local T=$((10#$H*60+10#$M)); [ "$T" -ge 1320 ] && [ "$T" -lt 1410 ]; }  # 22:00-23:30

next_target() {  # 下一个严格未来的22:30 epoch
  local T=$(date -d "$FIRETIME" +%s) NOW=$(date +%s)
  [ "$T" -le "$NOW" ] && T=$(date -d "tomorrow $FIRETIME" +%s)
  echo "$T"
}

TARGET=$(next_target); NOW=$(date +%s); SLEEP=$(( TARGET - NOW ))
echo "$(date +%s) ignite-${LABEL}挂轨:睡眠${SLEEP}s至$(date -d @$TARGET '+%F %T') owner=p2-devin ser=$SER rounds=$ROUNDS" >> "$LOGF"
sleep "$SLEEP"

# ──窗口校验硬闸:睡醒后不在窗内=记录MISS退出,永不补点──
if ! in_window; then
  echo "$(date +%s) MISS:唤醒时刻$(date '+%T')不在22:00-23:30窗内,顺延次夜(白日误点灭绝)" >> "$LOGF"
  rm -f "$PIDF"; exit 0
fi

cd "$REPO/spike/doctor" || exit 1
PORT=17934; [ "${SER:0:4}" != "ba0d" ] && PORT=17933
adb -s "$SER" forward tcp:$PORT localabstract:pilotdroid_agent >/dev/null 2>&1
# v3 nit根治后(t2):runner原生PD_ND_LOG环境变量,实跑即仓库字节(审计零gap,sed时代终结)
PD_ND_LOG=/tmp/nightdogfood-${SER:0:4}-${LABEL}.log PD_INTERVAL=$INTERVAL PD_RENEW=1 nohup bash nightdogfood.v2.sh "$SER" "$ROUNDS" >/tmp/nd-${LABEL}-${SER:0:4}.out 2>&1 &
echo "$(date +%s) IGNITED $SER pid=$! rounds=$ROUNDS interval=$INTERVAL" >> "$LOGF"
rm -f "$PIDF"
