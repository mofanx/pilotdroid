#!/bin/bash
# harness 语料矩阵采集：stroke×noise×size×contrast 拉丁采样 24 帧
# 用法: gen-corpus.sh <serial> <outdir>
set -e
SERIAL="${1:?serial}"; OUT="${2:?outdir}"
PKG=com.pilotdroid.ocrharness
mkdir -p "$OUT"
# 拉丁采样 24 帧:覆盖 stroke{1,3,5} noise{0,1,2} size{32,48,72} contrast{0,1} 全值域
MATRIX="
1 1 0 32 0
2 3 1 48 0
3 5 2 72 0
4 1 1 72 1
5 3 2 32 1
6 5 0 48 1
7 1 2 48 0
8 3 0 72 0
9 5 1 32 0
10 1 0 48 1
11 3 1 72 1
12 5 2 32 1
13 1 2 72 0
14 3 0 32 0
15 5 1 48 0
16 1 1 32 1
17 3 2 48 1
18 5 0 72 1
19 1 0 72 0
20 3 1 32 0
21 5 2 48 0
22 1 2 32 1
23 3 0 48 1
24 5 1 72 1
"
echo "$MATRIX" | while read -r seed stroke noise size contrast; do
    [ -z "$seed" ] && continue
    name="harness_s${seed}_st${stroke}_n${noise}_sz${size}_c${contrast}"
    adb -s "$SERIAL" shell am force-stop $PKG >/dev/null 2>&1 </dev/null
    adb -s "$SERIAL" shell am start -n $PKG/.HarnessActivity \
        --ei seed $seed --ef stroke $stroke --ei noise $noise \
        --ei size $size --ei contrast $contrast >/dev/null 2>&1 </dev/null
    sleep 2
    adb -s "$SERIAL" shell screencap -p /data/local/tmp/hf.png 2>/dev/null </dev/null
    adb -s "$SERIAL" pull /data/local/tmp/hf.png "$OUT/$name.png" >/dev/null 2>&1 </dev/null
    adb -s "$SERIAL" pull /sdcard/Android/data/$PKG/files/harness_gt.json "$OUT/$name.gt.json" >/dev/null 2>&1 </dev/null
    items=$(python3 -c "import json;print(len(json.load(open('$OUT/$name.gt.json'))['items']))" 2>/dev/null || echo 0)
    echo "$name: $items items"
done
adb -s "$SERIAL" shell am force-stop $PKG >/dev/null 2>&1
echo "== corpus done: $(ls $OUT/harness_*.png 2>/dev/null | wc -l) frames =="
