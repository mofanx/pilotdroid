#!/bin/bash
# inject-power-noise.sh — 失败诱发臂注入器(spike-only,白天标定+夜批次诱发两用)
# 机制:KEYCODE_POWER单次按压(诱发源鉴定§327:WAKEUP/静默通知阴性,POWER阳性,
# latency 2-4s)——拟真噪声类=误触电源键。用法: inject-power-noise.sh <serial> <点火时刻epoch> <间隔s> <轮次列表,逗号分隔>
# 在指定轮次的interval中段(轮开始后interval/2)注入;注入即写日志供收割对照。
SER="${1:?serial}"; T0="${2:?ignite_epoch}"; IV="${3:?interval}"; RLIST="${4:?rounds_csv}"
LOG="${PD_INJECT_LOG:-/tmp/inject-noise.log}"
for R in ${RLIST//,/ }; do
  # 第R轮起始时刻 ≈ T0+(R-1)*IV+46(首轮测试时长),注入点=轮起始-IV/2(上一轮结束后中段)
  AT=$(( T0 + (R-1)*IV - IV/2 ))
  NOW=$(date +%s); [ "$AT" -le "$NOW" ] && continue
  sleep $(( AT - NOW ))
  adb -s "$SER" shell input keyevent KEYCODE_POWER 2>/dev/null
  echo "$(date +%s) INJECT R$R KEYCODE_POWER ser=$SER" >> "$LOG"
done
