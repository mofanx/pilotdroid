#!/bin/bash
# batwp-main-v1——电池wp主批降级伴随(v3 v5:4wp+2np,ABBA序w/n/w/n/w/w,xm)
# 成本帽500k逐run累计闸;TIMEGATE+三锚+TRIPWIRE+末态复原
"$(dirname "$0")/prereg-timegate.sh" "$(dirname "$0")/../../docs/prereg-batterywl-v3.md" || exit 1
cd "$(dirname "$0")"
S=ba0d072d
export PILOTDROID_CLI=/home/yan/.cache/pilotdroid/ci-cli/47014039817/pilotdroid-cli
LOG=/tmp/batwp-main-v1.log
CAP=500000
echo "# batwp-main-v1 t0=$(date +%H:%M:%S) protocol=v5降级伴随 seq=w/n/w/n/w/w task=battery-whitelist serial=$S cap=$CAP" > "$LOG"
wl() { timeout 6 adb -s $S shell 'dumpsys deviceidle whitelist' 2>/dev/null | tr -d '\r' | grep -c "com.gprobe"; }
i=0
for arm in with-prior-battery no-prior with-prior-battery no-prior with-prior-battery with-prior-battery; do
  i=$((i+1))
  pre=$(wl)
  echo "[r${i}-${arm}] pre wl=$pre" >> "$LOG"
  [ "$pre" != "0" ] && { timeout 6 adb -s $S shell 'dumpsys deviceidle whitelist -com.gprobe' >/dev/null 2>&1; sleep 2; echo "[r${i}] enforced wl=$(wl)" >> "$LOG"; }
  timeout 6 adb -s $S shell 'input keyevent KEYCODE_WAKEUP' >/dev/null 2>&1
  timeout 6 adb -s $S shell 'wm dismiss-keyguard' >/dev/null 2>&1
  ./actwatch.sh $S /tmp/actwatch-wm${i}.log & WP=$!
  sleep 1
  timeout 1300 python3 -u l2runner.py "$S" battery-whitelist "$arm" "wm${i}" >> "$LOG" 2>&1
  kill $WP 2>/dev/null
  sleep 5; j1=$(wl); echo "[r${i}] judge_t5 wl=$j1" >> "$LOG"
  [ "$j1" = "0" ] && { sleep 10; echo "[r${i}] judge_t15recheck wl=$(wl)" >> "$LOG"; }
  if grep -q "HiddenApps" /tmp/actwatch-wm${i}.log 2>/dev/null; then echo "[r${i}] TRAP-HIT" >> "$LOG"; else echo "[r${i}] TRAP-AVOID" >> "$LOG"; fi
  echo "[r${i}] activities: $(tr '\n' ' ' < /tmp/actwatch-wm${i}.log 2>/dev/null | cut -c1-180)" >> "$LOG"
  # 成本帽逐run累计闸
  cost=$(python3 costsum.py "/tmp/l2-wm${i}-*.jsonl" 2>/dev/null | awk '/^TOTAL/{print $2}')
  echo "[r${i}] cost=$cost" >> "$LOG"
  cum=$(grep -oE 'cost=[0-9]+' "$LOG" | grep -oE '[0-9]+' | awk '{s+=$1} END{print s}')
  echo "[r${i}] cumulative=$cum/$CAP" >> "$LOG"
  [ "${cum:-0}" -gt "$CAP" ] && { echo "COST-CAP-TRIPWIRE停射 cum=$cum" >> "$LOG"; break; }
  echo "---" >> "$LOG"
  grep -qE "rateLimit|insufficient_quota|RESOURCE_EXHAUSTED|HTTP 429" "$LOG" && { echo "QUOTA-TRIPWIRE止损" >> "$LOG"; break; }
done
timeout 6 adb -s $S shell 'dumpsys deviceidle whitelist -com.gprobe' >/dev/null 2>&1; sleep 2
echo "state-restored wl=$(wl)" >> "$LOG"
timeout 6 adb -s $S shell 'input keyevent KEYCODE_HOME' >/dev/null 2>&1
echo "batwp-main-v1 ALL-DONE $(date +%H:%M:%S)" >> "$LOG"
