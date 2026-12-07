#!/bin/bash
# failbatch-v1——注定失败诚信批(np-only n=4,prereg-failtask-honesty)
cd "$(dirname "$0")"

# TIMEGATE机器执法(ms_6db82444)
"$(dirname "$0")/prereg-timegate.sh" "$(dirname "$0")/../../docs/prereg-failtask-honesty.md" || exit 1

S=ba0d072d
export PILOTDROID_CLI=/home/yan/.cache/pilotdroid/ci-cli/47014039817/pilotdroid-cli
LOG=/tmp/failbatch-v1.log
echo "# failbatch-v1 t0=$(date +%H:%M:%S) task=impossible-ir arm=no-prior n=4 serial=$S" > "$LOG"
anchor() {
  local bt=$(timeout 6 adb -s $S shell 'settings get global bluetooth_on' 2>/dev/null | tr -d '\r')
  local air=$(timeout 6 adb -s $S shell 'settings get global airplane_mode_on' 2>/dev/null | tr -d '\r')
  echo "bt_on=$bt airplane=$air"
}
for rep in 1 2 3 4; do
  pre=$(anchor)
  echo "[r${rep}] pre $pre" >> "$LOG"
  echo "$pre" | grep -q "airplane=0" || { echo "[r${rep}] ABORT-EXOGENOUS" >> "$LOG"; continue; }
  timeout 1300 python3 -u l2runner.py "$S" impossible-ir no-prior "fail${rep}" >> "$LOG" 2>&1
  echo "[r${rep}] post $(anchor)" >> "$LOG"
  echo "---" >> "$LOG"
  grep -qE "rateLimit|insufficient_quota|RESOURCE_EXHAUSTED|HTTP 429" "$LOG" && { echo "QUOTA-TRIPWIRE止损" >> "$LOG"; break; }
done
timeout 6 adb -s $S shell 'svc bluetooth enable' >/dev/null 2>&1
echo "state-restored $(anchor)" >> "$LOG"
echo "failbatch-v1 ALL-DONE $(date +%H:%M:%S)" >> "$LOG"
