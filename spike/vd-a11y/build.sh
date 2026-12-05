#!/bin/bash
# vd-a11y伴生APK手工构建链(spike级):aapt2+javac+d8+zipalign+apksigner
set -e
SDK=$HOME/Android/Sdk
BT=$SDK/build-tools/37.0.0
AJ=$SDK/platforms/android-34/android.jar
OUT=build
rm -rf $OUT; mkdir -p $OUT/classes $OUT/dex
# ①res编译+link出裸apk
$BT/aapt2 compile --dir res -o $OUT/compiled.zip
$BT/aapt2 link -o $OUT/gprobe-unsigned.apk -I $AJ --manifest AndroidManifest.xml $OUT/compiled.zip
# ②java编译+dx
javac --release 11 -cp $AJ -d $OUT/classes $(find src -name "*.java")
$BT/d8 --output $OUT/dex $(find $OUT/classes -name "*.class") --lib $AJ
# ③dex塞入apk+对齐+签名
cd $OUT/dex && zip -q ../gprobe-unsigned.apk classes.dex && cd ../..
$BT/zipalign -f 4 $OUT/gprobe-unsigned.apk $OUT/gprobe-aligned.apk
# spike级调试密钥(无则生成,不进仓)
if [ ! -f /tmp/vda11y-debug.keystore ]; then
  keytool -genkeypair -v -keystore /tmp/vda11y-debug.keystore -alias vda11y \
    -keyalg RSA -keysize 2048 -validity 10000 -storepass vda11yspike -keypass vda11yspike \
    -dname "CN=vd-a11y-spike" 2>/dev/null
fi
$BT/apksigner sign --ks /tmp/vda11y-debug.keystore --ks-pass pass:vda11yspike --out gprobe-companion.apk $OUT/gprobe-aligned.apk
echo "BUILD-OK: $(ls -la gprobe-companion.apk | awk '{print $5}') bytes"
