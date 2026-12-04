#!/bin/bash
# l2batch——L2测量级批量矩阵发射器(§158硬状态,续波一键)
# 矩阵:TASKS×ARMS×SERIALS×N,同机串行跨机并行
# 用法: bash l2batch.sh [n-per-cell]   默认3
cd "$(dirname "$0")"
N=${1:-3}
SERIALS="emulator-5554 ba0d072d CFE6R21525008201"
# 双臂(成分分离尺)同机背靠背:消除设备方差,臂间唯一变量=IA先验
for serial in $SERIALS; do
(
  # 免疫闸:污染机跳过不烧免费窗
  python3 ../e2e/envhealth.py "$serial" >/dev/null 2>&1 || { echo "$serial QUARANTINED"; exit 3; }
  for rep in $(seq 1 $N); do
    for task in wifi-off wifi-on bt-off; do
      # ABBA序(§161 t3复核):消时序混杂
      if [ $((rep % 2)) -eq 1 ]; then ARMS="no-prior with-prior"; else ARMS="with-prior no-prior"; fi
      for arm in $ARMS; do
        tag="b${rep}"
        timeout 1300 python3 -u l2runner.py "$serial" "$task" "$arm" "$tag" \
          >> "/tmp/l2batch-${serial//[.:]/_}.log" 2>&1
        echo "---" >> "/tmp/l2batch-${serial//[.:]/_}.log"
        # 波次检查点:错误响应特征侦察——限免cap触碰则止损(§159配额纪律)
        if grep -qE "rateLimit|rate_limit|insufficient_quota|"429"|RESOURCE_EXHAUSTED|HTTP 429" "/tmp/l2batch-${serial//[.:]/_}.log" 2>/dev/null; then
          echo "QUOTA-TRIPWIRE: 错误特征出现,本机批次止损" >> "/tmp/l2batch-${serial//[.:]/_}.log"
          exit 4
        fi
      done
    done
  done
  # 末态复原保险:测量结束wifi/bt归位开(用户设备纪律)
  adb -s "$serial" shell svc wifi enable 2>/dev/null
  adb -s "$serial" shell svc bluetooth enable 2>/dev/null
  adb -s "$serial" shell cmd wifi set-wifi-enabled enabled 2>/dev/null
  adb -s "$serial" shell cmd bluetooth_manager enable 2>/dev/null
  echo "state-restored $serial" >> "/tmp/l2batch-${serial//[.:]/_}.log"
) &
done
wait
echo "l2batch ALL-DONE"
