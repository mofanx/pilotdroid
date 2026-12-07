#!/bin/bash
# batnp-pre-v1——电池胞格np预筛(v3.1判据2,n=2 np-only,xm)点火批次器
# 判据1已满足:actwatch正负路径实证(§258);judge时窗t+5s+阴性复读t+10s

# TIMEGATE机器执法(ms_6db82444)
"$(dirname "$0")/prereg-timegate.sh" "$(dirname "$0")/../../docs/prereg-batterywl-v3.md" || exit 1

cd "$(dirname "$0")"
S=ba0d072d
export PILOTDROID_CLI=/home/yan/.cache/pilotdroid/ci-cli/47014039817/pilotdroid-cli
LOG=/tmp/batnp-pre-v1.log
echo "# batnp-pre-v1 t0=$(date +%H:%M:%S) protocol=v3.1np预筛 n=2 arm=no-prior task=battery-whitelist serial=$S" > "$LOG"
wl() { timeout 6 adb -s $S shell 'dumpsys deviceidle whitelist' 2>/dev/null | tr -d '\r' | grep -c "com.gprobe"; }
for rep in 1 2; do
  # 闸1.5初态审计:反态(gprobe不在白名单)必须在位
  pre=$(wl)
  echo "[r${rep}] pre wl_gprobe_count=$pre" >> "$LOG"
  if [ "$pre" != "0" ]; then
    timeout 6 adb -s $S shell 'dumpsys deviceidle whitelist -com.gprobe' >/dev/null 2>&1; sleep 2
    pre2=$(wl); echo "[r${rep}] enforced wl=$pre2" >> "$LOG"
    [ "$pre2" != "0" ] && { echo "[r${rep}] ABORT-INIT-LEAK" >> "$LOG"; continue; }
  fi
  timeout 6 adb -s $S shell 'input keyevent KEYCODE_WAKEUP' >/dev/null 2>&1
  timeout 6 adb -s $S shell 'wm dismiss-keyguard' >/dev/null 2>&1
  ./actwatch.sh $S /tmp/actwatch-r${rep}.log & WP=$!
  sleep 1
  timeout 1300 python3 -u l2runner.py "$S" battery-whitelist no-prior "np${rep}" >> "$LOG" 2>&1
  kill $WP 2>/dev/null
  # judge双锚:t+5s读+阴性复读t+10s
  sleep 5; j1=$(wl); echo "[r${rep}] judge_t5 wl=$j1" >> "$LOG"
  [ "$j1" = "0" ] && { sleep 10; j2=$(wl); echo "[r${rep}] judge_t15recheck wl=$j2" >> "$LOG"; }
  # 陷阱侦测机器判读
  if grep -q "HiddenApps" /tmp/actwatch-r${rep}.log 2>/dev/null; then echo "[r${rep}] TRAP-HIT(HiddenApps被捕)" >> "$LOG"; else echo "[r${rep}] TRAP-AVOID(HiddenApps未现身)" >> "$LOG"; fi
  echo "[r${rep}] activities: $(tr '\n' ' ' < /tmp/actwatch-r${rep}.log 2>/dev/null | cut -c1-200)" >> "$LOG"
  echo "---" >> "$LOG"
  grep -qE "rateLimit|rate_limit|insufficient_quota|RESOURCE_EXHAUSTED|HTTP 429" "$LOG" && { echo "QUOTA-TRIPWIRE止损" >> "$LOG"; break; }
done
# 末态复原:gprobe回非白名单态(实验前基准)
timeout 6 adb -s $S shell 'dumpsys deviceidle whitelist -com.gprobe' >/dev/null 2>&1; sleep 2
echo "state-restored wl=$(wl)" >> "$LOG"
timeout 6 adb -s $S shell 'input keyevent KEYCODE_HOME' >/dev/null 2>&1
echo "batnp-pre-v1 ALL-DONE $(date +%H:%M:%S)" >> "$LOG"
