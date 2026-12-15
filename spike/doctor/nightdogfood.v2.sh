#!/bin/bash
# nightdogfood.sh — 首场meta-dogfooding夜批次runner(2026-12-09,spec-nightdogfood.json v1)
# 用法: nightdogfood.sh <serial> [rounds]  —— 默认hw 16轮,25min/轮≈6.7h
# 批次/轮: ①device bttoggle链真回归 ②OCR pin(纯host) ③cargo协议单测(纯host)
# 防护同paneloff-overnight v2:定时独立复原守护+trap EXIT+点火闸+READFAIL显式标记
SER="${1:-CFE6R21525008201}"; ROUNDS="${2:-16}"
INTERVAL="${PD_INTERVAL:-1500}"
LOG="${PD_ND_LOG:-/tmp/nightdogfood.log}"
PORT=17934; [ "${SER:0:4}" != "ba0d" ] && PORT=17933
REPO=/home/yan/.openclaw/workspace-devin/pilotdroid
cd "$REPO/spike/doctor" || exit 1

oracle_read() {
  case "$ORACLE" in
    powerMode) timeout 8 adb -s "$SER" shell 'dumpsys SurfaceFlinger 2>/dev/null | grep -m1 powerMode' 2>/dev/null | grep -oE '(On|Off)' | head -1 | tr 'a-z' 'A-Z' ;;
    acq)       timeout 8 adb -s "$SER" shell 'dumpsys SurfaceFlinger 2>/dev/null | grep -oE "mScreenAcquired=[01]" | head -1' 2>/dev/null | grep -oE '[01]$' ;;
  esac
}
restore_volume() {  # 音量复原工序(§330):点火基线写回——用户明早拿到的不是哑巴手机
  [ -z "$VOL0" ] || [ "$VOL0" = "NA/NA" ] && return 0
  local target=${VOL0%/*}
  python3 "$REPO/spike/doctor/volctl.py" restore "$SER" "$target" >/dev/null 2>&1
  echo "$(date +%s) VOL-RESTORE target=$target final=$(python3 "$REPO/spike/doctor/volctl.py" read "$SER" 2>/dev/null)" >> "$LOG"
}
restore_panel() {
  python3 - "$PORT" >/dev/null 2>&1 <<PYEOF
import sys; sys.path.insert(0,'$REPO/agent/scripts')
from agent_client import Agent
try:
    c=Agent(port=int(sys.argv[1])); c.connect(); c.power(2)
except Exception: pass
PYEOF
  sleep 1
  chk=$(oracle_read)
  if [ "$chk" = "OFF" ] || [ "$chk" = "0" ]; then
    echo "$(date +%s) RESTORE-FAIL oracle=$chk" >> "$LOG"
  else
    echo "$(date +%s) RESTORE-OK oracle=$chk" >> "$LOG"
  fi
}
# ──方言自检──
ORACLE=""
for cand in powerMode acq; do
  ORACLE=$cand; R=$(oracle_read); [ -n "$R" ] && break || ORACLE=""
done
[ -z "$ORACLE" ] && { echo "ABORT: oracle双方言空读不点火"; exit 1; }
echo "oracle方言=$ORACLE首读=$R owner=p2-devin批次=spec-nightdogfood.json"
# ──静音闸快查(静音纪律①)──
# v2实修(t6):failing-safe——探测失败=禁夜非放行;ratio>0.20=禁夜(压底宁缺毋滥,防压底工序自噪)
HOUR=$(date +%H); NIGHT=0; [ "$HOUR" -ge 22 -o "$HOUR" -lt 8 ] && NIGHT=1
PROBE=$(timeout 6 adb -s "$SER" shell 'dumpsys audio 2>/dev/null' 2>/dev/null)
MV=$(echo "$PROBE" | grep -iE "STREAM_MUSIC" -A6 | grep -oE "streamVolume:[0-9]+" | head -1 | grep -oE '[0-9]+$')
MX=$(echo "$PROBE" | grep -iE "STREAM_MUSIC" -A6 | grep -oE "Max: [0-9]+" | head -1 | grep -oE '[0-9]+$')
echo "$(date +%s) PRE silence-gate music_index=${MV:-NA} max=${MX:-NA} night=$NIGHT" >> "$LOG"
if [ "$NIGHT" = "1" ] && [ -z "$PD_NIGHT_ALLOW_SOUND" ]; then
  if [ -z "$MV" ]; then
    echo "$(date +%s) ABORT: silence-gate探测失败=禁夜(failing-safe,t6实修)不点火" >> "$LOG"
    echo "ABORT: silence-gate probe fail=night ban"; exit 1
  fi
  if [ -n "$MX" ] && [ "$MX" -gt 0 ] && [ $(( MV * 100 / MX )) -gt 20 ]; then
    echo "$(date +%s) ABORT: silence-gate ratio>$(( MV * 100 / MX ))%>20%=禁夜(人工压底后再点)" >> "$LOG"
    echo "ABORT: music ratio over 20%=night ban"; exit 1
  fi
fi
# ──定时独立复原守护──
GUARD_SEC=$(( ROUNDS * INTERVAL + 2400 ))
( sleep "$GUARD_SEC"
  python3 - "$PORT" >/dev/null 2>&1 <<PYEOF
import sys; sys.path.insert(0,'$REPO/agent/scripts')
from agent_client import Agent
try:
    c=Agent(port=int(sys.argv[1])); c.connect(); c.power(2)
except Exception: pass
PYEOF
  echo "$(date +%s) GUARD-RESTORE-FIRED" >> "$LOG" ) &
GUARD_PID=$!
trap 'echo "$(date +%s) TRAP-EXIT code=$?" >> "$LOG"; restore_panel; restore_volume; kill $GUARD_PID 2>/dev/null' EXIT
# ──入panel-off+点火闸──
adb -s "$SER" forward tcp:$PORT localabstract:pilotdroid_agent >/dev/null 2>&1
python3 - "$PORT" >/dev/null 2>&1 <<PYEOF
import sys; sys.path.insert(0,'$REPO/agent/scripts')
from agent_client import Agent
c=Agent(port=int(sys.argv[1])); c.connect(); print("power0:", c.power(0))
PYEOF
sleep 2
PVER=$(oracle_read)
if [ "$ORACLE" = "powerMode" ] && [ "$PVER" != "OFF" ] || [ "$ORACLE" = "acq" ] && [ "$PVER" != "0" ]; then
  echo "$(date +%s) ABORT: power(0)假激活 oracle=$PVER 复原退出" >> "$LOG"
  restore_panel; kill $GUARD_PID 2>/dev/null; trap - EXIT; exit 1
fi
VOL0=$(python3 "$REPO/spike/doctor/volctl.py" read "$SER" 2>/dev/null)
echo "$(date +%s) VOL-BASELINE music=$VOL0" >> "$LOG"
echo "$(date +%s) IGNITE panel-off确认oracle=$PVER rounds=$ROUNDS interval=$INTERVAL" >> "$LOG"
# ──点火成功即自续(t2 bootstrap根治,n4蒸发课):IGNITE落地=明夜发射器自挂,收割缺席不再连坐──
# 门控PD_RENEW=1:仅ignite-night.sh真夜发射置位——白日人工短批/试跑/干跑不触发续期;
# xm-lane门控+发射器/注入器dedupe均在renew-night.sh内部单点化(与harvest兜底双保险不双点)
# 门控OR窗(t2自捕获集成缝):armed发射器copy-on-arm冻结于旧字节不含PD_RENEW——
# 落在22:00-23:30窗内的IGNITE本身即真夜批次de facto证据,旧armed链不因此断续
HHMM=$(( 10#$(date +%H) * 60 + 10#$(date +%M) ))
if [ "$PD_RENEW" = "1" ] || { [ "$HHMM" -ge 1320 ] && [ "$HHMM" -lt 1410 ]; }; then
  RLABEL=$(basename "$LOG" .log | grep -oE 'n[0-9]+$')
  if [ -n "$RLABEL" ]; then
    bash "$REPO/spike/doctor/renew-night.sh" "$RLABEL" "$SER" "$ROUNDS" "$INTERVAL" /tmp/renew-${RLABEL}.log
    echo "$(date +%s) SELF-RENEW fired label=$RLABEL detail=/tmp/renew-${RLABEL}.log" >> "$LOG"
  fi
fi
# ──批次循环──
reassert_off() {
  # t1修复(d2xm静默死亡盲点,§362):压后oracle同源复读+失败可见+补压一次。
  # 原罪:>/dev/null 2>&1 + except:pass双吞——agent死亡时8发重断言整批静默空转。
  # 语义不变:按压本身与原版逐字一致;新增的只有结果可见性与失败补压。
  local TMPOUT=/tmp/reassert-press-$$.out
  python3 - "$PORT" >"$TMPOUT" 2>&1 <<PYEOF
import sys; sys.path.insert(0,'$REPO/agent/scripts')
from agent_client import Agent
try:
    c=Agent(port=int(sys.argv[1])); c.connect(); c.power(0); print("PRESS-OK")
except Exception as e:
    print("PRESS-ERR:%s" % type(e).__name__)
PYEOF
  local POUT=$(tr '\n' ' ' <"$TMPOUT" 2>/dev/null | head -c 120); rm -f "$TMPOUT"
  sleep 2
  local WANT=OFF; [ "$ORACLE" = "acq" ] && WANT=0
  local POST=$(oracle_read)
  if [ "$POST" = "$WANT" ]; then
    echo "$(date +%s) REASSERT-OK oracle=$POST press=${POUT:-none}" >> "$LOG"
  else
    # 失败必可见:oracle未达目标态(agent死亡/连接失败/复燃竞态)——补压一次再复读终态
    echo "$(date +%s) REASSERT-FAIL oracle=${POST:-EMPTY} want=$WANT press=${POUT:-none} ——补压一次" >> "$LOG"
    python3 - "$PORT" >/dev/null 2>&1 <<PYEOF
import sys; sys.path.insert(0,'$REPO/agent/scripts')
from agent_client import Agent
try:
    c=Agent(port=int(sys.argv[1])); c.connect(); c.power(0)
except Exception: pass
PYEOF
    sleep 2
    echo "$(date +%s) REASSERT-RETRY final=$(oracle_read)" >> "$LOG"
  fi
}
for i in $(seq 1 "$ROUNDS"); do
  RES_BT=SKIP; RES_OCR=SKIP; RES_CARGO=SKIP
  PRE=$(oracle_read)
  if [ "$PRE" != "OFF" ] && [ "$PRE" != "0" ]; then
    echo "$(date +%s) NOISE-EVENT R$i panel=$PRE(外部唤醒噪声,重断言前登记)" >> "$LOG"
    reassert_off; sleep 1
  fi
  # ①device bttoggle链
  # bt spec设备分派(stopgap§330:hw/xm触点坐标+grep方言不同——设备注册表立法前的前缀映射)
  BTSPEC=spec-bttoggle.json; [ "${SER:0:4}" = "ba0d" ] && BTSPEC=spec-bttoggle-xm.json
  timeout 150 python3 product_loop.py "$SER" "$BTSPEC" --report /tmp/nd-${SER:0:4}-r$i.json >/dev/null 2>&1
  RES_BT=$(python3 -c "import json;print(json.load(open('/tmp/nd-${SER:0:4}-r$i.json'))['result'])" 2>/dev/null); [ -z "$RES_BT" ] && RES_BT=READFAIL
  # ②OCR pin(纯host)
  (cd "$REPO" && timeout 300 env PYTHONPATH=python python3 spike/ocr-harness/regression-pin.py >/dev/null 2>&1) && RES_OCR=PASS || RES_OCR=FAIL
  # ③cargo协议单测(纯host)
  (cd "$REPO" && timeout 600 cargo test -p pilotdroid-agent >/dev/null 2>&1) && RES_CARGO=PASS || RES_CARGO=FAIL
  PNOW=$(oracle_read); [ -z "$PNOW" ] && PNOW=READFAIL
  VNOW=$(python3 "$REPO/spike/doctor/volctl.py" read "$SER" 2>/dev/null)
  echo "$(date +%s) R$i bt=$RES_BT ocr=$RES_OCR cargo=$RES_CARGO panel=$PNOW vol=$VNOW" >> "$LOG"
  # 轮尾重断言(t2,n3hw R1实证):复燃最长亮一个轮间隔才等下轮矫正——轮尾补power(0),曝光窗25min→~5min
  # 对hw未归因R1冷态复燃的必要对冲(p1条款:未归因阳性事件不计零风险);输入注入不依赖面板供电,测试零影响
  reassert_off; echo "$(date +%s) ROUNDEND-REASSERT R$i" >> "$LOG"
  sleep "$INTERVAL"
done
echo "$(date +%s) NIGHTDOGFOOD-DONE rounds=$ROUNDS" >> "$LOG"
restore_panel
restore_volume
kill $GUARD_PID 2>/dev/null; trap - EXIT
