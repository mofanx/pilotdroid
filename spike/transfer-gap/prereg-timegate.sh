#!/bin/bash
# 时序链机器执法(ms_6db82444):点火前prereg commit龄<600s拒绝——防7秒贴线空心化
# 用法: source prereg-timegate.sh <prereg文件路径> || exit 1
ptg_check() {
  local f="$1"
  local repo=$(git -C "$(dirname "$(readlink -f "$f")")" rev-parse --show-toplevel 2>/dev/null)
  [ -z "$repo" ] && echo "TIMEGATE-ERR:not-in-repo $f" && return 1
  local abs=$(readlink -f "$f")
  local rel=${abs#$repo/}
  local ct=$(git -C "$repo" log -1 --format=%ct -- "$rel" 2>/dev/null)
  [ -z "$ct" ] && echo "TIMEGATE-ERR:no-commit $f——prereg未commit禁止点火" && return 1
  local now=$(date +%s); local age=$((now-ct))
  if [ "$age" -lt 600 ]; then
    echo "TIMEGATE-REJECT:prereg commit龄${age}s<600s——deliberation窗未过,拒绝点火"
    return 1
  fi
  echo "TIMEGATE-PASS:prereg commit龄${age}s≥600s"
  return 0
}
ptg_check "$1"
