#!/bin/bash
# 手工工具链构建 harness APK——无 gradle 依赖
set -e
SDK=$HOME/Android/Sdk
BT=$(ls -d $SDK/build-tools/* | sort -V | tail -1)
PJAR=$(ls -d $SDK/platforms/android-3*/android.jar | sort -V | tail -1)
cd "$(dirname "$0")"
rm -rf out && mkdir -p out/classes

echo "== aapt2 link =="
$BT/aapt2 compile --dir res -o out/res.zip
$BT/aapt2 link -o out/harness-unsigned.apk -I "$PJAR" \
    --manifest AndroidManifest.xml \
    --java out/gen \
    out/res.zip

echo "== javac =="
javac -source 8 -target 8 -bootclasspath "$PJAR" \
    -cp "$PJAR" -d out/classes \
    src/com/pilotdroid/ocrharness/HarnessActivity.java 2>&1 | grep -v "deprecat\|bootstrap" || true

echo "== d8 =="
mkdir -p out/dex
$BT/d8 --release --min-api 24 --output out/dex out/classes/com/pilotdroid/ocrharness/*.class

echo "== assemble =="
cd out
cp harness-unsigned.apk harness-aligned.apk
zip -q harness-aligned.apk classes.dex 2>/dev/null || (cd dex && zip -q ../harness-aligned.apk classes.dex)
cd ..
cp assets/fonts/*.ttf out/fonts/ 2>/dev/null || (mkdir -p out/fonts && cp assets/fonts/*.ttf out/fonts/)
cd out/fonts && zip -q ../harness-aligned.apk assets/fonts/*.ttf 2>/dev/null || {
  mkdir -p assets/fonts && cp *.ttf assets/fonts/ && zip -q ../harness-aligned.apk assets/fonts/*.ttf
}
cd ../..

echo "== sign =="
KS=debug.keystore
[ -f "$KS" ] || keytool -genkeypair -v -keystore "$KS" -alias androiddebugkey \
    -keyalg RSA -keysize 2048 -validity 10000 -storepass android -keypass android \
    -dname "CN=Android Debug,O=Android,C=US" 2>/dev/null
$BT/apksigner sign --ks "$KS" --ks-pass pass:android --out out/ocr-harness.apk out/harness-aligned.apk
echo "OK: $(ls -la out/ocr-harness.apk | awk '{print $5}') bytes"
