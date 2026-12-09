#!/bin/bash
# panel-off过夜实证发射器 v2(2026-12-09 t1重修:三坑修复+任务循环双轨)
# 用法: paneloff-overnight.sh <serial> [hours] —— 默认xm 8h,15min采样+30min任务循环
# 防护:①定时独立复原守护进程(主脚本死屏照样亮) ②trap EXIT异常复原 ③尾段正常复原
#       oracle方言自动选型+自检空读ABORT;adb空读=READFAIL显式标记;uptime戳分辨host休眠
SER="${1:-ba0d072d}"; HRS="${2:-8}"
INTERVAL="${PD_INTERVAL:-900}"   # 采样间隔秒,dry-run可压小
SAMPLES="${PD_SAMPLES:-$((HRS*4))}"
LOG=/tmp/paneloff-overnight.log
TLOG=/tmp/paneloff-tasks.log
PORT=17934; [ "${SER:0:4}" != "ba0d" ] && PORT=17933

restore_panel() {
  python3 - "$PORT" >/dev/null 2>&1 <<PYEOF
import sys; sys.path.insert(0,'/home/yan/.openclaw/workspace-devin/pilotdroid/agent/scripts')
from agent_client import Agent
try:
    c=Agent(port=int(sys.argv[1])); c.connect(); c.power(2)
except Exception: pass
PYEOF
  sleep 1
  local chk
  chk=$(oracle_read)
  if [ "$chk" = "OFF" ] || [ "$chk" = "0" ]; then
    echo "$(date +%s) RESTORE-FAIL oracle=$chk" >> "$LOG"
  else
    echo "$(date +%s) RESTORE-OK oracle=$chk" >> "$LOG"
  fi
}

oracle_read() {
  case "$ORACLE" in
    powerMode) timeout 8 adb -s "$SER" shell 'dumpsys SurfaceFlinger 2>/dev/null | grep -m1 powerMode' 2>/dev/null | grep -oE '(On|Off)' | head -1 | tr 'a-z' 'A-Z' ;;
    acq)       timeout 8 adb -s "$SER" shell 'dumpsys SurfaceFlinger 2>/dev/null | grep -oE "mScreenAcquired=[01]" | head -1' 2>/dev/null | grep -oE '[01]$' ;;
  esac
}

# ──方言自动选型+自检(读到空=ABORT)──
ORACLE=""
for cand in powerMode acq; do
  ORACLE=$cand; R=$(oracle_read)
  [ -n "$R" ] && break || ORACLE=""
done
[ -z "$ORACLE" ] && { echo "ABORT: 双方言oracle均空读,设备/读径死亡,不点火"; exit 1; }
echo "oracle方言=$ORACLE 首读=$R"

# ──定时独立复原守护(主脚本全灭也保底亮屏)──
GUARD_SEC=$(( SAMPLES * INTERVAL + 1800 ))
( sleep "$GUARD_SEC"; PORT=$PORT ORACLE=$ORACLE SER=$SER
  python3 - "$PORT" >/dev/null 2>&1 <<PYEOF
import sys; sys.path.insert(0,'/home/yan/.openclaw/workspace-devin/pilotdroid/agent/scripts')
from agent_client import Agent
try:
    c=Agent(port=int(sys.argv[1])); c.connect(); c.power(2)
except Exception: pass
PYEOF
  echo "$(date +%s) GUARD-RESTORE-FIRED" >> "$LOG" ) &
GUARD_PID=$!

# ──异常trap复原──
trap 'echo "$(date +%s) TRAP-EXIT code=$?" >> "$LOG"; restore_panel; kill $GUARD_PID 2>/dev/null' EXIT

# ──入panel-off(fail-fast,无死径兜底)──
adb -s "$SER" forward tcp:$PORT localabstract:pilotdroid_agent >/dev/null 2>&1
python3 - "$PORT" <<PYEOF
import sys; sys.path.insert(0,'/home/yan/.openclaw/workspace-devin/pilotdroid/agent/scripts')
from agent_client import Agent
try:
    c=Agent(port=int(sys.argv[1])); c.connect()
    print("power-off:",c.power(0).get('payload'))
except Exception as e:
    print("FATAL: agent径panel-off激活失败,abort",e); sys.exit(1)
PYEOF
[ $? -ne 0 ] && { echo "ABORT: panel-off未激活,不启动空监测"; exit 1; }

echo "ts oracle wakefulness host_uptime_s" > "$LOG"
echo "ts task_result panel_off_at_task" > "$TLOG"
PVER=$(oracle_read)
if [ "$ORACLE" = "powerMode" ] && [ "$PVER" != "OFF" ] || [ "$ORACLE" = "acq" ] && [ "$PVER" != "0" ]; then
  echo "ABORT: power(0)返回ok但oracle未灭($ORACLE=$PVER)——假激活防护,复原并退出"
  restore_panel; kill $GUARD_PID 2>/dev/null; trap - EXIT; exit 1
fi
echo "panel-off已入:$ORACLE=$PVER,监测${SAMPLES}样本+任务循环启动(守护pid=$GUARD_PID,${GUARD_SEC}s后兜底复原)"

cd "$(dirname "$0")"
for i in $(seq 1 "$SAMPLES"); do
  A=$(oracle_read); [ -z "$A" ] && A="READFAIL"
  W=$(timeout 8 adb -s "$SER" shell 'dumpsys power 2>/dev/null | grep -m1 mWakefulness=' 2>/dev/null | sed 's/.*=//' | tr -d ' \r'); [ -z "$W" ] && W="READFAIL"
  U=$(cut -d' ' -f1 /proc/uptime | cut -d. -f1)
  echo "$(date +%s) $A $W $U" >> "$LOG"
  # ──任务循环:每2样本(30min)一轮蓝牙翻转链,oracle独立双轨──
  if [ $(( i % 2 )) -eq 0 ]; then
    SPEC=spec-bttoggle.json; [ "${SER:0:4}" = "ba0d" ] && SPEC=spec-bttoggle-xm.json
    timeout 150 python3 product_loop.py "$SER" "$SPEC" --report /tmp/ovn-task-r$i.json >/dev/null 2>&1
    TR=$(python3 -c "import json;print(json.load(open('/tmp/ovn-task-r$i.json'))['result'])" 2>/dev/null); [ -z "$TR" ] && TR="READFAIL"
    PNOW=$(oracle_read); [ -z "$PNOW" ] && PNOW="READFAIL"
    echo "$(date +%s) $TR $PNOW" >> "$TLOG"
  fi
  sleep "$INTERVAL"
done
echo "$(date +%s) OVERNIGHT-DONE" >> "$LOG"
# ──尾段正常复原+撤守护──
restore_panel
kill $GUARD_PID 2>/dev/null
trap - EXIT
