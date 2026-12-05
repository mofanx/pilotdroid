#!/bin/bash
# xm VD-a11y命中证法一键脚本(授权后执行):建VD→锚settings→TAP→验态变
S=${1:-ba0d072d}
echo "①服务在岗检查:"
timeout 8 adb -s $S logcat -d 2>/dev/null | grep GPROBE | tail -2
echo "②VD建屏:"
timeout 8 adb -s $S shell "cd /data/local/tmp && CLASSPATH=/data/local/tmp/vdmake.dex nohup app_process /system/bin VdMake > /data/local/tmp/vdmake.out 2>&1 &" >/dev/null 2>&1
sleep 4; VDID=$(timeout 6 adb -s $S shell "cat /data/local/tmp/vdmake.out 2>/dev/null" | tr -d '\r' | grep -oE '[0-9]+' | head -1)
echo "VD-ID=$VDID"
[ -z "$VDID" ] && { echo "建屏失败——xm须先push vdmake.dex: adb push vdmake/dex/classes.dex /data/local/tmp/vdmake.dex"; exit 1; }
echo "③settings锚定VD:"
timeout 8 adb -s $S shell "am start --display $VDID -n com.android.settings/.Settings" >/dev/null 2>&1; sleep 4
echo "④TAP注入(did=$VDID):"
timeout 6 adb -s $S logcat -c 2>/dev/null
timeout 8 adb -s $S shell "am broadcast -a com.gprobe.TAP --ei did $VDID --ef x 360 --ef y 300 --ei dur 80" >/dev/null 2>&1; sleep 2.5
timeout 6 adb -s $S logcat -d 2>/dev/null | grep GPROBE | tail -2
echo "⑤VD态变读回:"
timeout 8 adb -s $S shell "dumpsys activity activities | grep -A6 \"Display #$VDID\" | grep -oE 'com.android.settings/\.[A-Za-z]+|settings.intelligence/\.[A-Za-z.]+' | head -1" 2>/dev/null
echo "(非.Settings主页态=命中证法阳性)"
