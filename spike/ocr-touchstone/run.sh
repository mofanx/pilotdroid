#!/bin/bash
# ocr-touchstone 一键钉:PILOTDROID_SERIAL=<serial> ./run.sh [pin...]
cd "$(dirname "$0")"
PILOTDROID_SERIAL="${PILOTDROID_SERIAL:-ba0d072d}"
python3 touchstone.py "$PILOTDROID_SERIAL" "$@"
