#!/bin/bash
# renew-night.sh — 续期挂轨共享原语(t2 bootstrap根治抽取,双保险去重单点化)
#  callers: nightdogfood.v2.sh(IGNITE即自续=主) + harvest-night.sh(收割尾段=兜底)
#  双保险不双点:pidfile+活体双重dedupe——先挂者赢,后到者observe-only
#  xm-lane限定(night-ops第五节):hw臂永人工派工不进自动续期;
#  注入器伴随按最新spec的xm injection_arm授权字段条件化携带,非硬编码
# 用法: renew-night.sh <cur_label> <serial> [rounds] [interval] [reportfile]
CLABEL="${1:?cur label}"; SER="${2:?serial}"; ROUNDS_EXP="${3:-16}"; IV="${4:-1500}"; REPORT="${5:-/dev/null}"
REPO=/home/yan/.openclaw/workspace-devin/pilotdroid
SHORT=${SER:0:4}
# xm-lane门控:非xm前缀/label含hw后缀=干净跳过(算术暴毙雷t6教训——先于一切算术)
[ "$SHORT" != "ba0d" ] && { echo "- 续期: 非xm臂(skip auto-renewal,hw人工派工)" >> "$REPORT"; exit 0; }
case "$CLABEL" in n[0-9]) ;; n[0-9][0-9]) ;; n[0-9][0-9][0-9]) ;; *) echo "- 续期: label=$CLABEL非纯数字夜编号形态(skip,算术暴毙防御)" >> "$REPORT"; exit 0;; esac
NLNUM=$(( ${CLABEL#n} + 1 )); NLABEL="n${NLNUM}"
alive() { [ -f "$1" ] && ps -p "$(cat "$1" 2>/dev/null)" --no-headers >/dev/null 2>&1; }
# ①发射器(dedupe:pidfile活体在轨则不重复挂)
if ! alive /tmp/ignite-${NLABEL}.pid; then
  nohup bash "$REPO/spike/doctor/ignite-night.sh" "$NLABEL" "$SER" "$ROUNDS_EXP" "$IV" >/dev/null 2>&1 &
  echo "- 续期: ${NLABEL}发射器已挂轨(pid=$!,22:30自动点火,caller=$(basename $0))" >> "$REPORT"
else
  echo "- 续期: ${NLABEL}发射器已在轨,不重复挂" >> "$REPORT"
fi
# ②注入器伴随(授权字段条件化)
LATEST_SPEC=$(ls -v "$REPO"/spike/doctor/spec-night[0-9]*.json 2>/dev/null | tail -1)
XM_ARM=$(python3 -c "import json
try: print(json.load(open('$LATEST_SPEC'))['devices']['xm']['injection_arm'])
except Exception: print(False)" 2>/dev/null)
if [ "$XM_ARM" = "True" ]; then
  if ! alive /tmp/inject-${NLABEL}xm.pid; then
    WATCH=/tmp/nightdogfood-${SHORT}-${NLABEL}.log
    nohup bash "$REPO/spike/doctor/inject-companion.sh" "${NLABEL}xm" "$SER" 22:32 "$WATCH" 4,8,12 "$IV" >/dev/null 2>&1 &
    echo "- 续期: ${NLABEL}xm注入器伴随已挂轨(22:32,授权arm=True,spec=$(basename "$LATEST_SPEC"))" >> "$REPORT"
  else
    echo "- 续期: ${NLABEL}xm注入器伴随已在轨,不重复挂" >> "$REPORT"
  fi
else
  echo "- 续期: xm injection_arm=False/授权未在档——被动夜续期(注入器不挂)" >> "$REPORT"
fi
