#!/bin/bash
# nightwatch-deadman.sh — 死开关巡检(t2,n4蒸发课:编排层静默失败的唯一兜底)
# 判据:过去36h内无任何夜批次runner日志活动(/tmp/nightdogfood-*-n*.log mtime)
#   ——链条健康的充要证据是"每夜都有新log";无=点火链已死,无论死于哪一环
# 报警三通道:①stdout+exit1(cron/人工) ②/tmp/nightwatch-ALERT落旗(晨检哨兵)
#   ③ntfy推送(若~/.config/pilotdroid/ntfy-topic在档,免配置降级沉默)
# 用法: nightwatch-deadman.sh  —— cron建议: 0 9 * * * (每日09:00,收割后/点火前)
# 设计课:判门行住在收割里=收割死了无人能发现"什么都没发生"——死开关必须独立于人肉链
WINDOW_SEC=$(( 36 * 3600 ))
NOW=$(date +%s)
FRESH=""
for f in /tmp/nightdogfood-*-n*.log; do
  [ -f "$f" ] || continue
  MT=$(stat -c %Y "$f" 2>/dev/null) || continue
  [ $(( NOW - MT )) -lt "$WINDOW_SEC" ] && { FRESH="$f"; break; }
done
if [ -n "$FRESH" ]; then
  echo "OK: 36h内有批次活动($(basename "$FRESH"),mtime $(date -d @$(stat -c %Y "$FRESH") '+%F %T'))——链条活体"
  rm -f /tmp/nightwatch-ALERT
  exit 0
fi
MSG="ALERT: 过去36h无任何夜批次活动——点火链已死(n4式蒸发),需人工复种:bash ignite-night.sh n<NEXT> ba0d072d 16 1500 &"
echo "$(date '+%F %T') $MSG" | tee /tmp/nightwatch-ALERT
# ntfy通道(可选,topic文件单行——server/topic或全URL,在档才推)
NCF=$HOME/.config/pilotdroid/ntfy-topic
[ -f "$NCF" ] && curl -sf -m 8 -d "$MSG" "$(cat "$NCF")" >/dev/null 2>&1
exit 1
