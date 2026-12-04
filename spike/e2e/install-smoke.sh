#!/usr/bin/env bash
# install-smoke.sh — post-publish distribution smoke (run AFTER <VER> publish)
#
# 前置：v<VER> release 已 publish（非 draft）+ PyPI 上 pilotdroid==<VER> 可见。
# 本脚本验证分发叙事端到端可用——之前所有 e2e 都跑 dev-tree，安装产物从未
# 实测过（M14 发现：whl 仅 u2shim+agent_client，无 CLI 二进制无 agent.jar，
# 纯 pip 用户必须另装 pilotdroid-cli；M15 起 whl 自带 lazy-bootstrap CLI）。
#
# 用法: spike/e2e/install-smoke.sh [serial]   每步打印 PASS/FAIL，末尾汇总。

# 串行互斥自持锁(nit 根治):本套件运行期持有 suite.lock,
# 他套件闸以 flock 探针检测(替代 pgrep -f 假阳性族,§102)
source "$(dirname "$0")/../e2e/suitelock.sh" 2>/dev/null || source "$(dirname "$0")/suitelock.sh"
suite_lock_take "${PILOTDROID_SERIAL:-${1:-ba0d072d}}"
#legacy-lockline: exec 9>/tmp/pilotdroid-suite.lock
if ! flock -n 9 2>/dev/null; then
    echo "FATAL: 另一设备套件在跑(suite.lock 被持)——严格串行纪律" >&2
    exit 2
fi

set -u
# 被测发布版本；下个 milestone 只需改这一处（或 env 覆盖）。
VER="${PILOTDROID_SMOKE_VER:-0.16.5}"
SERIAL="${1:-${PILOTDROID_SERIAL:-}}"
ADB=(adb); [ -n "$SERIAL" ] && ADB+=( -s "$SERIAL" )
V="$(mktemp -d)"; trap 'rm -rf "$V"' EXIT
pass=0; fail=0
ok()  { echo "PASS: $1"; pass=$((pass+1)); }
bad() { echo "FAIL: $1"; fail=$((fail+1)); }
# SKIP 响亮化(发版闸假绿洞修复):静默 SKIP 曾让设备腿从未执行却总体
# 绿色出门——SKIP 必须视觉上无法忽略。
loudskip() {
  echo "!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!"
  echo "!! SKIP: $1"
  echo "!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!"
}

echo "=== 0. PyPI index 可见性轮询（publish 后索引传播有延迟）==="
python3 -m venv "$V/venv"
for i in $(seq 1 12); do
  if "$V/venv/bin/pip" index versions pilotdroid 2>/dev/null | grep -qw "$VER"; then
    ok "pilotdroid==$VER visible on PyPI index (try $i)"; break
  fi
  [ "$i" = 12 ] && bad "pilotdroid==$VER not visible after ~60s"
  sleep 5
done

echo "=== 1. pip install pilotdroid (venv) ==="
"$V/venv/bin/pip" -q install "pilotdroid==$VER" \
  && ok "pip install pilotdroid==$VER" || bad "pip install pilotdroid==$VER"

echo "=== 2. import u2shim ==="
"$V/venv/bin/python" -c "from pilotdroid import u2shim" \
  && ok "import pilotdroid.u2shim" || bad "import pilotdroid.u2shim"

echo "=== 2b. shim 符号面（xpath-lite 打包回归防）==="
# xpath-lite 首现于 post-0.6.2 的 M23 批次（≥0.6.3 的 wheel 才含
# Device.xpath/_xp_eval）——对 ≤0.6.2 已发布版本无条件断言会误红。
# 版本门槛化：VER≥0.6.3 断言存在性（拦打包回归），否则 SKIP。
if [ "$(printf '0.6.3\n%s\n' "$VER" | sort -V | head -1)" = "0.6.3" ]; then
  "$V/venv/bin/python" - <<'PY' && ok "Device.xpath + _xp_eval present" || bad "shim xpath-lite symbols missing"
import xml.etree.ElementTree as ET
from pilotdroid import u2shim
assert callable(getattr(u2shim.Device, "xpath", None)), "Device.xpath missing"
root = ET.fromstring('<hierarchy><node text="OK" bounds="[0,0][1,1]"/></hierarchy>')
assert u2shim._xp_eval(root, "OK"), "_xp_eval shorthand miss"
PY
else
  loudskip "Device.xpath check gated on VER>=0.6.3 (VER=$VER lacks xpath-lite)"
fi

echo "=== 3. pip-only 用户的错误提示可行动（应指到 pilotdroid-cli 而非 pilotdroid setup）==="
"$V/venv/bin/python" - <<'PY' && ok "connect error message actionable" || bad "connect error message still dead-ends"
import inspect
from pilotdroid import u2shim
src = inspect.getsource(u2shim._detect_port)
assert "pilotdroid-cli" in src, "error path lacks pilotdroid-cli pointer"
assert "run `pilotdroid setup`" not in src, "dead-end hint still present"
PY

echo "=== 3b. bootstrap 真链：venv 内 pilotdroid-cli --version ==="
# 真用户旅程：pip 装的 console script 首跑下载→SHA256SUMS 校验→
# ~/.cache 缓存→os.execv。这是 whl lazy-bootstrap 的唯一端到端验
# （单测全 mock，真 URL 仅此处）。step4 的 gh download 仅作对照。
if [ "$(uname -s)" = Linux ] && [ "$(uname -m)" = x86_64 ]; then
  "$V/venv/bin/pilotdroid-cli" --version \
    && ok "bootstrap download→verify→exec" || bad "bootstrap chain"
else
  loudskip "bootstrap 下载路径按 host platform 取 asset，本机非 linux-x86_64"
fi

echo "=== 4. release 二进制 --version（linux x86_64，对照步）==="
# 对照：直接 gh 拉裸二进制验证 asset 本体可用；真用户路径是 3b/5 的
# console script（走 bootstrap）。v0.6.0 draft 已删——勿回退到旧 tag。
if [ "$(uname -s)" = Linux ] && [ "$(uname -m)" = x86_64 ]; then
  gh release download "v$VER" -p 'pilotdroid-cli-linux-x86_64' -D "$V" --clobber \
    && chmod +x "$V/pilotdroid-cli-linux-x86_64" \
    && "$V/pilotdroid-cli-linux-x86_64" --version \
    && ok "cli --version" || bad "cli download/--version"
else
  loudskip "非 linux-x86_64 host，改手动验证对应平台 asset"
fi

echo "=== 5. CLI setup + serve MCP 握手（需设备）==="
# 真用户路径：venv console script（bootstrap 缓存命中后零下载 execv）。
CLI="$V/venv/bin/pilotdroid-cli"
if [ -n "$SERIAL" ] && "${ADB[@]}" get-state >/dev/null 2>&1 && [ -x "$CLI" ]; then
  "$CLI" -s "$SERIAL" setup && ok "cli setup" || bad "cli setup"
  printf '%s\n' \
    '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"smoke","version":"0"}}}' \
    '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
    '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' \
    | "$CLI" -s "$SERIAL" serve 2>/dev/null | grep -q '"tools"' \
    && ok "serve MCP handshake + tools/list" || bad "serve MCP handshake"
else
  # 设备腿缺失整体 FAIL 化(发版闸假绿洞):本节是分发叙事唯一的
  # 真机端到端验,跳过它出门的"绿"是假的。无设备环境应显式失败,
  # 由执行者决定补设备还是接受风险——而不是默认放行。
  bad "device leg missing: serial='${SERIAL:-<empty>}' state=$("${ADB[@]}" get-state 2>&1 | head -1) cli_x=$([ -x "$CLI" ] && echo y || echo n) — 设备腿是发版闸硬要求,不可用 SKIP 搪塞"
fi

echo "=== summary: $pass pass / $fail fail ==="
[ "$fail" -eq 0 ]
