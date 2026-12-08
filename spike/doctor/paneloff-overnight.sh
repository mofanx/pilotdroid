#!/bin/bash
# panel-off过夜实证发射器(ms收割日t3):睡前一键——入panel-off+8h双oracle衰减监测
# 用法: paneloff-overnight.sh <serial> [hours] —— 默认8h,每15min采mScreenAcquired+mWakefulness
# host存活防护(p3 t2立法):GNOME sleep-inactive-ac-type=nothing实证无auto-suspend(2026-12-08);
# inhibit为纵深防御(需polkit交互授权,非交互会话不可得,失败无害降级);uptime戳才是审判官——样本缺口对照uptime跳变即知host是否休眠
if [ -z "$PD_INHIBITED" ]; then
  exec systemd-inhibit --what=sleep:idle --why="paneloff-overnight-8h" --mode=block env PD_INHIBITED=1 bash "$0" "$@" 2>/dev/null \
    || { echo "[warn] systemd-inhibit不可用,host电源策略须人工确认"; PD_INHIBITED=skip; }
fi
SER="${1:-CFE6R21525008201}"; HRS="${2:-8}"
SAMPLES=$((HRS*4))
echo "ts acquired wakefulness host_uptime_s" > /tmp/paneloff-overnight.log
# 入panel-off(agent本体径)
python3 - <<PYEOF
import sys; sys.path.insert(0,'/home/yan/.openclaw/workspace-devin/pilotdroid/agent/scripts')
from agent_client import Agent
try:
    c=Agent(port=17933); c.connect()
    print("overnight power-off:",c.power(0).get('payload'))
except Exception as e:
    print("agent径失败,spw兜底:",e)
    import subprocess
    subprocess.run(["adb","-s","$SER","shell","CLASSPATH=/data/local/tmp/spw.jar app_process /data/local/tmp SpikePower off"])
PYEOF
echo "panel-off已入,监测${HRS}h(${SAMPLES}样本)启动"
for i in $(seq 1 $SAMPLES); do
  A=$(adb -s $SER shell 'dumpsys SurfaceFlinger 2>/dev/null | grep -oE "mScreenAcquired=[01]" | head -1' 2>/dev/null | grep -oE '[01]$')
  W=$(adb -s $SER shell 'dumpsys power 2>/dev/null | grep -m1 mWakefulness= | sed "s/.*=//"' 2>/dev/null | tr -d ' \r')
  U=$(cut -d' ' -f1 /proc/uptime | cut -d. -f1)
  echo "$(date +%s) $A $W $U" >> /tmp/paneloff-overnight.log
  sleep 900
done
echo "OVERNIGHT-DONE" >> /tmp/paneloff-overnight.log
