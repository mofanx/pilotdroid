#!/bin/bash
# evil-probe负路径陪练APK构建(复用gprobe手工链,无res)
set -e
SDK=$HOME/Android/Sdk
BT=$SDK/build-tools/37.0.0
AJ=$SDK/platforms/android-34/android.jar
OUT=build-evil
rm -rf $OUT; mkdir -p $OUT/classes $OUT/dex
# 裸manifest link(无res)
echo '<?xml version="1.0" encoding="utf-8"?><manifest xmlns:android="http://schemas.android.com/apk/res/android" package="com.evilprobe"><application/></manifest>' > /dev/null  # placeholder防误用
$BT/aapt2 link -o $OUT/evil-unsigned.apk -I $AJ --manifest AndroidManifest.xml 2>/dev/null || {
  # aapt2 link无res时需要至少一个占位——用空res目录
  mkdir -p /tmp/evilres
  $BT/aapt2 compile --dir /tmp/evilres -o $OUT/compiled.zip 2>/dev/null || touch $OUT/compiled.zip
  $BT/aapt2 link -o $OUT/evil-unsigned.apk -I $AJ --manifest AndroidManifest.xml $OUT/compiled.zip
}
javac --release 11 -cp $AJ -d $OUT/classes $(find src -name "*.java")
$BT/d8 --output $OUT/dex $(find $OUT/classes -name "*.class") --lib $AJ
cd $OUT/dex && zip -q ../evil-unsigned.apk classes.dex && cd ../..
$BT/zipalign -f 4 $OUT/evil-unsigned.apk $OUT/evil-aligned.apk
# 负路径命门:evil-probe必须与gprobe异签名——同签则持有signature permission,测试无效
if [ ! -f /tmp/evil-debug.keystore ]; then
  keytool -genkeypair -v -keystore /tmp/evil-debug.keystore -alias evil -keyalg RSA -keysize 2048 -validity 10000 -storepass evilspike -keypass evilspike -dname "CN=evil-probe-distinct" 2>/dev/null
fi
$BT/apksigner sign --ks /tmp/evil-debug.keystore --ks-pass pass:evilspike --out evil-probe.apk $OUT/evil-aligned.apk
echo "EVIL-BUILD-OK: $(ls -la evil-probe.apk | awk '{print $5}') bytes"
