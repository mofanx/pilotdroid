#!/bin/bash
# ignite-night2.sh — 第二夜点火发射器(host侧,墙钟挂轨立法三触点:时刻/参数/owner)
# owner=p2-devin;fallback=首个在场成员;一键中止=kill $(cat /tmp/ignite-night2.pid)
# 裁决(§333):hw USB级离线三日未复——降级xm单机夜;xmi诱发臂=false(用户明示授权未达,
# mission约束)——纯被动复制品台对照夜,回归价值全保+活跃态桶xm首簇。
echo $$ > /tmp/ignite-night2.pid
TARGET=$(date -d "22:30" +%s 2>/dev/null)
NOW=$(date +%s)
[ "$TARGET" -le "$NOW" ] && TARGET=$(( NOW + 5 ))  # 已过22:30则立即点火(裁决登记)
SLEEP=$(( TARGET - NOW ))
echo "$(date +%s) ignite-night2挂轨:睡眠${SLEEP}s至22:30 owner=p2-devin" >> /tmp/ignite-night2.log
sleep "$SLEEP"
cd /home/yan/.openclaw/workspace-devin/pilotdroid/spike/doctor
# xm单机,16轮×1500s,v2 runner实档(非副本——今夜起LOG参数化缺失用环境补丁)
sed 's|LOG=/tmp/nightdogfood.log|LOG=/tmp/nightdogfood-xm-n2.log|' nightdogfood.v2.sh > /tmp/nd-n2-xm.sh
PD_INTERVAL=1500 nohup bash /tmp/nd-n2-xm.sh ba0d072d 16 >/tmp/nd-n2-xm.out 2>&1 &
echo "$(date +%s) IGNITED xm pid=$! rounds=16 interval=1500" >> /tmp/ignite-night2.log
