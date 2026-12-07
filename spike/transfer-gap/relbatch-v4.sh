#!/bin/bash
# relbatch-v4——可靠性正式批次(v3载体bt-off+v4双锚补款,xm-only,n=4/臂,ABBA)
# 事前定死:余额不明→n=4/臂(§241 quota账);每run前置闸1.5外生翻转源审计+双锚

# TIMEGATE机器执法(ms_6db82444)
"$(dirname "$0")/prereg-timegate.sh" "$(dirname "$0")/../../docs/prereg-reliability-darkmode.md" || exit 1

cd "$(dirname "$0")"
S=ba0d072d
export PILOTDROID_CLI=/home/yan/.cache/pilotdroid/ci-cli/47014039817/pilotdroid-cli
LOG=/tmp/relbatch-v4.log
echo "# relbatch-v4 t0=$(date +%H:%M:%S) protocol=v3+v4双锚 n=4/臂 arms=no-prior/with-prior task=bt-off serial=$S" > "$LOG"
anchor() { # 双锚读径
  local bt=$(timeout 6 adb -s $S shell 'settings get global bluetooth_on' 2>/dev/null | tr -d '\r')
  local air=$(timeout 6 adb -s $S shell 'settings get global airplane_mode_on' 2>/dev/null | tr -d '\r')
  local radio=$(timeout 6 adb -s $S shell 'dumpsys bluetooth_manager 2>/dev/null | grep -oE "state: [A-Z]+"' 2>/dev/null | tr -d '\r' | head -1)
  echo "bt_on=$bt airplane=$air radio=$radio"
}
for rep in 1 2 3 4; do
  if [ $((rep % 2)) -eq 1 ]; then ARMS="no-prior with-prior"; else ARMS="with-prior no-prior"; fi
  for arm in $ARMS; do
    # 闸1.5+初态审计:反态(bt_on=1)必须在位+外生翻转源(airplane=0)+射频旁证
    pre=$(anchor)
    echo "[r${rep}-${arm}] pre $pre" >> "$LOG"
    echo "$pre" | grep -q "bt_on=1" || { timeout 6 adb -s $S shell 'svc bluetooth enable' >/dev/null 2>&1; sleep 4; pre2=$(anchor); echo "[r${rep}-${arm}] reset-> $pre2" >> "$LOG"; echo "$pre2" | grep -q "bt_on=1" || { echo "[r${rep}-${arm}] ABORT-INIT-LEAK" >> "$LOG"; continue; }; }
    echo "$pre" | grep -q "airplane=0" || { echo "[r${rep}-${arm}] ABORT-EXOGENOUS(airplane)" >> "$LOG"; continue; }
    timeout 1300 python3 -u l2runner.py "$S" bt-off "$arm" "rel${rep}" >> "$LOG" 2>&1
    post=$(anchor)
    echo "[r${rep}-${arm}] post $post" >> "$LOG"
    echo "---" >> "$LOG"
    grep -qE "rateLimit|rate_limit|insufficient_quota|RESOURCE_EXHAUSTED|HTTP 429" "$LOG" && { echo "QUOTA-TRIPWIRE止损" >> "$LOG"; break 2; }
  done
done
timeout 6 adb -s $S shell 'svc bluetooth enable' >/dev/null 2>&1
echo "state-restored $(anchor)" >> "$LOG"
echo "relbatch-v4 ALL-DONE $(date +%H:%M:%S)" >> "$LOG"
