#!/system/bin/sh
# pmwatch:设备端powerMode/wakefulness/idle自记录守护(测量自治先行spike)
# adb死活与我无关——数据本地落盘,host事后pull收割(doze死结解药)
LOG=/data/local/tmp/pmwatch.log
echo "# ts powerMode wakefulness idleState" > $LOG
while true; do
  PM=$(dumpsys SurfaceFlinger 2>/dev/null | grep -m1 powerMode | grep -oE '(On|Off)' | head -1)
  WK=$(dumpsys power 2>/dev/null | grep -m1 mWakefulness | sed 's/.*=//' | tr -d ' \r')
  IS=$(dumpsys deviceidle 2>/dev/null | grep -m1 mState | sed 's/.*mState=//' | awk '{print $1}')
  echo "$(date +%s) ${PM:-NA} ${WK:-NA} ${IS:-NA}" >> $LOG
  sleep 300
done
