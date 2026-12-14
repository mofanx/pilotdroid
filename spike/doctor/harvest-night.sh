#!/bin/bash
# harvest-night.sh — 夜批次收割机械执行+自动续期(spike-only)
# 用法: harvest-night.sh <label> <serial> <date> [rounds_expected]
# 判门行立法(§334):无IGNITE行=点火未发生,不记账不归因;有IGNITE无DONE=批次中断如实记账
# 尾段自动续期:挂下一夜发射器(空窗灭绝)——无论本夜成败,次夜是其自身的新夜
LABEL="${1:?}"; SER="${2:?}"; DATE="${3:?}"; ROUNDS_EXP="${4:-16}"
REPO=/home/yan/.openclaw/workspace-devin/pilotdroid
SHORT=${SER:0:4}
BLOG=/tmp/nightdogfood-${SHORT}-${LABEL}.log
ILOG=/tmp/ignite-${LABEL}.log
REPORT=$REPO/spike/doctor/harvest-${LABEL}.md
NDJSON=$REPO/spike/doctor/dogfood-nights.ndjson
DEVNAME=hw; [ "$SHORT" = "ba0d" ] && DEVNAME=xm

echo "# harvest-${LABEL} (${DEVNAME}/${SER}) 收割于 $(date '+%F %T')" > "$REPORT"

# ──①点火成败判门先行──
if [ ! -f "$BLOG" ] || ! grep -q IGNITE "$BLOG" 2>/dev/null; then
  echo "点火未发生(无IGNITE行)——不记账不归因(判门行立法)" | tee -a "$REPORT"
  exit 0
fi
echo "- 点火判门: IGNITE行存在 ✓" >> "$REPORT"

# ──②轮次数据提取──
RLINES=$(grep -cE '^[0-9]+ R[0-9]+ bt=' "$BLOG")
BT_OK=$(grep -E '^[0-9]+ R[0-9]+ bt=' "$BLOG" | grep -c 'bt=SUCCESS')
OCR_OK=$(grep -E '^[0-9]+ R[0-9]+ bt=' "$BLOG" | grep -c 'ocr=PASS')
CARGO_OK=$(grep -E '^[0-9]+ R[0-9]+ bt=' "$BLOG" | grep -c 'cargo=PASS')
OFF_N=$(grep -E '^[0-9]+ R[0-9]+ bt=' "$BLOG" | grep -c 'panel=OFF')
NOISE=$(grep -c 'NOISE-EVENT' "$BLOG")
DONE=$(grep -c 'NIGHTDOGFOOD-DONE' "$BLOG")
RESTORE_PANEL=$(grep -oE 'RESTORE-(OK|FAIL)[^$]*' "$BLOG" | tail -1)
VOLRESTORE_LINE=$(grep 'VOL-RESTORE' "$BLOG" | tail -1)
VOLBASE=$(grep -oE 'VOL-BASELINE music=[0-9]+/[0-9]+' "$BLOG" | tail -1 | grep -oE '[0-9]+/' | tr -d /)
FIRST_VOL=$(grep -E '^[0-9]+ R1 ' "$BLOG" | grep -oE 'vol=[0-9]+' | head -1 | tr -d 'vol=')
LAST_VOL=$(grep -E '^[0-9]+ R[0-9]+ bt=' "$BLOG" | tail -1 | grep -oE 'vol=[0-9]+' | tr -d 'vol=')
{
  echo "- 轮次: ${RLINES}/${ROUNDS_EXP}完成 DONE=$DONE"
  echo "- 回归: bt=${BT_OK}/${RLINES} ocr=${OCR_OK}/${RLINES} cargo=${CARGO_OK}/${RLINES}"
  echo "- panel: OFF样本=${OFF_N}/${RLINES} NOISE-EVENT=${NOISE}(纯被动夜预期0)"
  echo "- 音量: 基线=${VOLBASE} 首轮=${FIRST_VOL} 末轮=${LAST_VOL}(漂移观测)"
  echo "- 复原: panel=${RESTORE_PANEL:-无行} vol行=${VOLRESTORE_LINE:-无行}"
} >> "$REPORT"

# ──③VOL-BASELINE复原核验(音量复原工序考)——独立当前读数对基线──
NOWVOL=$(python3 "$REPO/spike/doctor/volctl.py" read "$SER" 2>/dev/null)
NOWMV=${NOWVOL%/*}
if [ "$DONE" = "0" ]; then
  echo "- VOL复原核验: SKIP(批次未完结,当前${NOWVOL}非末态)" >> "$REPORT"; VOLVER=SKIP
elif [ -n "$VOLBASE" ] && [ "$NOWMV" = "$VOLBASE" ]; then
  echo "- VOL复原核验: PASS(当前${NOWVOL}=基线${VOLBASE})" >> "$REPORT"; VOLVER=PASS
else
  echo "- VOL复原核验: FAIL(当前${NOWVOL}≠基线${VOLBASE})——哑巴机事故在册!" >> "$REPORT"; VOLVER=FAIL
fi

# ──④发射器挂轨全链复盘──
if [ -f "$ILOG" ]; then
  ARM=$(head -1 "$ILOG" | grep -oE '^[0-9]+')
  FIRE=$(grep IGNITED "$ILOG" | grep -oE '^[0-9]+' | tail -1)
  if [ -n "$ARM" ] && [ -n "$FIRE" ]; then
    echo "- 挂轨全链: 挂轨$(date -d @$ARM '+%T')→点火$(date -d @$FIRE '+%T'),无人值守倒计时$(( (FIRE-ARM)/60 ))min命中" >> "$REPORT"
  fi
fi

# ──⑤ndjson落账(措辞闸:纯被动夜无注入无keeper,cluster按机分立)──
# nit1修复(§336幸存者偏差侧门):中断夜也落行标done=false——
# 批次中断夜零行=只有幸存夜进统计=系统性偏差;判据:无DONE且log mtime超40min静止=中断(批次死亡),
# 仍在跑(mtime新鲜)则正常跳过等下次收割
INTERRUPTED=0
if [ "$DONE" = "0" ] && [ -f "$BLOG" ]; then
  MT=$(stat -c %Y "$BLOG"); NOW=$(date +%s)
  [ $(( NOW - MT )) -gt 2400 ] && INTERRUPTED=1
fi
if { [ "$DONE" -ge 1 ] || [ "$INTERRUPTED" = "1" ]; } && [ ! -f /tmp/.ndjson-${LABEL}-${SHORT}-written ]; then
  FAILS=$(( RLINES - OFF_N ))
  DONE_FLAG=$([ "$DONE" -ge 1 ] && echo true || echo false) python3 - "$NDJSON" "$DATE" "$DEVNAME" "$RLINES" "$FAILS" "$OFF_N" "$NOISE" "$LABEL" <<'PYEOF'
import sys, json, os
DONE_FLAG = os.environ.get("DONE_FLAG") == "true"
path, date, dev, trials, fails, offs, noise, label = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4]), int(sys.argv[5]), int(sys.argv[6]), int(sys.argv[7]), sys.argv[8]
# tier按注入器日志实证(非硬编码):glob兼容xm臂label+xm后缀命名,有成功INJECT行=induced
import glob as _g
tier = "passive-no-injection"
for _f in _g.glob("/tmp/inject-noise-%s*.log" % label):
    try:
        if "INJECT R" in open(_f).read():
            tier = "induced-injection"
            break
    except OSError:
        pass
row = {"date": date, "device": dev, "done": DONE_FLAG, "trials": trials, "failures": fails, "off_samples": offs,
       "on_samples": trials-offs, "tier": tier, "noise_events": noise,
       "interval_s": 1500, "cluster_id": label,
       "note": "纯被动夜(用户注入授权未达)——无keeper桶产出,回归价值+活跃态桶样本" if DONE_FLAG else "中断夜:批次死亡/未完静止>40min,部分数据如实记账——中断本身入基建账不归因产品"}
open(path,"a").write(json.dumps(row, ensure_ascii=False)+"\n")
print("ndjson落账:", json.dumps(row, ensure_ascii=False)[:80])
PYEOF
  touch /tmp/.ndjson-${LABEL}-${SHORT}-written
  echo "- ndjson: 已落账cluster=${LABEL}" >> "$REPORT"
else
  echo "- ndjson: 未落账(DONE=$DONE或已落)——未完结算 interfere 防重复" >> "$REPORT"
fi

# ──⑥自动续期:挂下一夜发射器(空窗灭绝,窗口校验硬闸在发射器内)──
# night-ops第五节裁决:n4起xm臂续期携带注入器——按最新spec-night*.json的xm injection_arm
# 条件化(honoring授权字段非硬编码);hw臂永人工派工不进自动续期
# t6复核修复:hw label(n3hw)使${LABEL#n}=3hw算术暴毙(bash算术错即死,实证)——
# 续期段整体门控xm-lane,hw收割干净跳过(立法本义:hw不自动续期)
if [ "$SHORT" != "ba0d" ]; then
  echo "- 续期: hw臂不自动续期(night-ops第五节)——下次点火需人工派工,见docs/night-ops.md第二节" >> "$REPORT"
  cat "$REPORT"
  exit 0
fi
NLNUM=$(( ${LABEL#n} + 1 ))
NLABEL="n${NLNUM}"
if [ ! -f /tmp/ignite-${NLABEL}.pid ] || ! ps -p "$(cat /tmp/ignite-${NLABEL}.pid 2>/dev/null)" --no-headers >/dev/null 2>&1; then
  nohup bash "$REPO/spike/doctor/ignite-night.sh" "$NLABEL" "$SER" "$ROUNDS_EXP" 1500 >/dev/null 2>&1 &
  echo "- 续期: ${NLABEL}发射器已挂轨(pid=$!,22:30自动点火,一键中止=kill)" >> "$REPORT"
else
  echo "- 续期: ${NLABEL}发射器已在轨,不重复挂" >> "$REPORT"
fi
# ──⑥b xm臂注入器伴随自动携带(授权状态条件化)──
LATEST_SPEC=$(ls -v "$REPO"/spike/doctor/spec-night[0-9]*.json 2>/dev/null | tail -1)
XM_ARM=$(python3 -c "import json,sys
try: print(json.load(open('$LATEST_SPEC'))['devices']['xm']['injection_arm'])
except Exception: print(False)" 2>/dev/null)
if [ "$SHORT" = "ba0d" ] && [ "$XM_ARM" = "True" ]; then
  if [ ! -f /tmp/inject-${NLABEL}xm.pid ] || ! ps -p "$(cat /tmp/inject-${NLABEL}xm.pid 2>/dev/null)" --no-headers >/dev/null 2>&1; then
    WATCH=/tmp/nightdogfood-${SHORT}-${NLABEL}.log
    nohup bash "$REPO/spike/doctor/inject-companion.sh" "${NLABEL}xm" "$SER" 22:32 "$WATCH" 4,8,12 1500 >/dev/null 2>&1 &
    echo "- 续期: ${NLABEL}xm注入器伴随已挂轨(22:32启动,授权在档arm=True,spec=$(basename $LATEST_SPEC))" >> "$REPORT"
  else
    echo "- 续期: ${NLABEL}xm注入器伴随已在轨,不重复挂" >> "$REPORT"
  fi
elif [ "$SHORT" = "ba0d" ]; then
  echo "- 续期: xm injection_arm=False/授权未在档——被动夜续期(注入器不挂)" >> "$REPORT"
fi
echo "- 提示: 续期=xm单机(注入臂随授权状态自动携带,night-ops第五节);hw臂下次点火需人工派工——见docs/night-ops.md第二节" >> "$REPORT"
cat "$REPORT"
