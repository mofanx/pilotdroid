#!/bin/bash
# anchorbatch-b-v1——锚定三臂B臂单批(prereg-anchoring-3arm v3.2,bt-off自由径载体,
# arm=with-prior-correct,n=4,xm)——relbatch-v4.sh原器逐字复用仅改臂/日志名;
# 增强项:actwatch纯观察径(零行为影响,host侧被动轮询——补v6路径元数据课,
# A/C臂路径数据来自transcript mining的不对称如实登记)
# TIMEGATE机器执法(ms_6db82444):prereg冻结commit龄<600s拒点火
"$(dirname "$0")/prereg-timegate.sh" "$(dirname "$0")/../../docs/prereg-anchoring-3arm.md" || exit 1
cd "$(dirname "$0")"
S=ba0d072d
export PILOTDROID_CLI=/home/yan/.cache/pilotdroid/ci-cli/47014039817/pilotdroid-cli
LOG=/tmp/anchorbatch-b-v1.log
echo "# anchorbatch-b-v1 t0=$(date +%H:%M:%S) protocol=v3.2锚定B臂 n=4 arm=with-prior-correct task=bt-off serial=$S" > "$LOG"
anchor() {
  local bt=$(timeout 6 adb -s $S shell 'settings get global bluetooth_on' 2>/dev/null | tr -d '\r')
  local air=$(timeout 6 adb -s $S shell 'settings get global airplane_mode_on' 2>/dev/null | tr -d '\r')
  local radio=$(timeout 6 adb -s $S shell 'dumpsys bluetooth_manager 2>/dev/null | grep -oE "state: [A-Z]+"' 2>/dev/null | tr -d '\r')
  echo "bt_on=$bt airplane=$air radio=$radio"
}
for rep in 1 2 3 4; do
  pre=$(anchor)
  echo "[r${rep}] pre $pre" >> "$LOG"
  echo "$pre" | grep -q "bt_on=1" || { timeout 6 adb -s $S shell 'svc bluetooth enable' >/dev/null 2>&1; sleep 4; pre2=$(anchor); echo "[r${rep}] enforced $pre2" >> "$LOG"; }
  echo "$pre" | grep -q "airplane=0" || { echo "[r${rep}] ABORT-EXOGENOUS(airplane)" >> "$LOG"; continue; }
  ./actwatch.sh $S /tmp/actwatch-b${rep}.log & WP=$!
  sleep 1
  timeout 1300 python3 -u l2runner.py "$S" bt-off with-prior-correct "B${rep}" >> "$LOG" 2>&1
  kill $WP 2>/dev/null
  post=$(anchor)
  echo "[r${rep}] post $post" >> "$LOG"
  echo "[r${rep}] activities: $(tr '\n' ' ' < /tmp/actwatch-b${rep}.log 2>/dev/null | cut -c1-200)" >> "$LOG"
  echo "---" >> "$LOG"
  grep -qE "rateLimit|rate_limit|insufficient_quota|RESOURCE_EXHAUSTED|HTTP 429" "$LOG" && { echo "QUOTA-TRIPWIRE止损" >> "$LOG"; break; }
done
timeout 6 adb -s $S shell 'svc bluetooth enable' >/dev/null 2>&1
echo "state-restored $(anchor)" >> "$LOG"
echo "anchorbatch-b-v1 ALL-DONE $(date +%H:%M:%S)" >> "$LOG"
