#!/bin/bash
# inject-power-noise.sh v2 — 失败诱发臂注入器(spike-only)
# v2(t4复核补款):verify-and-repress——奇偶态缺陷实证(§328):失同步态首压=no-op,
# 压后4s读oracle仍Off则补压,最多3压,压数入log。oracle延迟教训:必须≥4s。
# 用法: inject-power-noise.sh <serial> <点火epoch> <间隔s> <轮次csv>
SER="${1:?serial}"; T0="${2:?ignite_epoch}"; IV="${3:?interval}"; RLIST="${4:?rounds_csv}"
LOG="${PD_INJECT_LOG:-/tmp/inject-noise.log}"
read_pm() { timeout 8 adb -s "$SER" shell 'dumpsys SurfaceFlinger 2>/dev/null | grep -m1 powerMode' 2>/dev/null | grep -oE '(On|Off)' | head -1; }
for R in ${RLIST//,/ }; do
  AT=$(( T0 + (R-1)*IV - IV/2 ))
  NOW=$(date +%s); [ "$AT" -le "$NOW" ] && continue
  sleep $(( AT - NOW ))
  PRESSES=0
  for try in 1 2 3; do
    adb -s "$SER" shell input keyevent KEYCODE_POWER 2>/dev/null
    PRESSES=$try; sleep 4
    [ "$(read_pm)" = "On" ] && break
  done
  echo "$(date +%s) INJECT R$R presses=$PRESSES final=$(read_pm) ser=$SER" >> "$LOG"
done
