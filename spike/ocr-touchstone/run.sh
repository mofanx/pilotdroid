#!/bin/bash
# ocr-touchstone 一键钉:PILOTDROID_SERIAL=<serial> ./run.sh [pin...]
# 串行互斥自持锁(t2 建制,同 u2suite/frozen-v1 闸,§136):防级联事故
# 第五度重演——并发双开后者响亮拒绝而非互毁证据
source "$(dirname "$0")/../e2e/suitelock.sh" 2>/dev/null || source "$(dirname "$0")/suitelock.sh"
suite_lock_take "${PILOTDROID_SERIAL:-ba0d072d}"
#legacy-lockline: exec 9>/tmp/pilotdroid-suite.lock
if ! flock -n 9 2>/dev/null; then
    echo "FATAL: 另一设备套件在跑(suite.lock 被持)——严格串行纪律" >&2
    exit 2
fi
cd "$(dirname "$0")"
PILOTDROID_SERIAL="${PILOTDROID_SERIAL:-ba0d072d}"
python3 touchstone.py "$PILOTDROID_SERIAL" "$@"
