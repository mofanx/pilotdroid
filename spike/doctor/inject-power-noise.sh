#!/bin/bash
# inject-power-noise.sh v3 — 失败诱发臂注入器,事件驱动(spike-only)
# v3(§330三洞同修):时钟驱动→事件驱动——watch runner日志R-1落账行,
# 出现后睡(IV-40-45)s注入(45=轮测试时长,轮距=IV+45实测),曝光窗钉检出前~40s:
# 漂移洞(轮距非1500)免疫/光害洞(12.5min→40s x3)/噪声蒸发洞(screen_off_timeout
# 实测xm=120s远短于interval——曝光窗必须短于timeout否则注入ON态自然熄灭不可分辨)。
# verify-and-repress保留:压后4s oracle仍Off补压,最多3压,presses/final入log。
# 用法: inject-power-noise.sh <serial> <runner_log> <间隔s> <轮次csv>
SER="${1:?serial}"; RLOG="${2:?runner_log}"; IV="${3:?interval}"; RLIST="${4:?rounds_csv}"
LOG="${PD_INJECT_LOG:-/tmp/inject-noise.log}"
read_pm() { timeout 8 adb -s "$SER" shell 'dumpsys SurfaceFlinger 2>/dev/null | grep -m1 powerMode' 2>/dev/null | grep -oE '(On|Off)' | head -1; }
for R in ${RLIST//,/ }; do
  PREV=$(( R - 1 ))
  # 事件等待:R-1落账行出现(5s轮询,超时=IV*2保死锁)
  WAITED=0
  while ! grep -q " R$PREV bt=" "$RLOG" 2>/dev/null; do
    sleep 5; WAITED=$(( WAITED + 5 ))
    [ "$WAITED" -gt $(( IV * 3 + 600 )) ] && { echo "$(date +%s) INJECT R$R ABORT: R$PREV落账等待超时" >> "$LOG"; continue 2; }  # timeout二刀(t2):第一刀修数值(IV*2→IV*3)没修等式——真实轮周期=IV+轮内执行(~1546s非1500s,n3实算);等待需求≈3×IV+4×exec-注入开销≈4705s对IV*3=4500结构性缺口~205s每夜必脱靶(R8/R12生产铁证);+600覆盖exec≤110s/轮(含cargo重编译病态),裕度成本=runner真死时晚10min放弃注入,零测量影响
  done
  # 轮R起始≈R-1落账+IV;注入点=轮起始前40s
  DELAY=$(( IV - 40 ))
  [ "$DELAY" -gt 0 ] && sleep "$DELAY"
  PRESSES=0
  for try in 1 2 3; do
    adb -s "$SER" shell input keyevent KEYCODE_POWER 2>/dev/null
    PRESSES=$try; sleep 4
    [ "$(read_pm)" = "On" ] && break
  done
  echo "$(date +%s) INJECT R$R presses=$PRESSES final=$(read_pm) ser=$SER" >> "$LOG"
done
