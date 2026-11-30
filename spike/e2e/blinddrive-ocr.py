#!/usr/bin/env python3
"""W2b 盲驾闭环实证:harness 纯视觉 loop——零 a11y 场景下
describe ocr:true → 文本匹配元素 → tap center → 再次 OCR 感知验证 hit 反馈。
用法: blinddrive-ocr.py <serial> [目标文本]
"""
import subprocess, json, time, sys, os

CLI = os.environ.get("PILOTDROID_CLI", "/home/yan/.cargo-target/pilotdroid/debug/pilotdroid-cli")
serial = sys.argv[1] if len(sys.argv) > 1 else "ba0d072d"

p = subprocess.Popen([CLI, "-s", serial, "serve"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
rid = 0
def call(method, params):
    global rid; rid += 1
    p.stdin.write(json.dumps({"jsonrpc":"2.0","id":rid,"method":method,"params":params})+"\n"); p.stdin.flush()
    while True:
        d = json.loads(p.stdout.readline())
        if d.get("id") == rid: return d

def tool(name, args):
    r = call("tools/call", {"name": name, "arguments": args})
    c = r["result"]["content"][0]["text"]
    try: return json.loads(c)
    except Exception: return {"raw": c}

call("initialize", {"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"bd","version":"1"}})
p.stdin.write(json.dumps({"jsonrpc":"2.0","method":"notifications/initialized"})+"\n"); p.stdin.flush()

MENU = ["开始游戏","继续冒险","设置","商店","背包","退出"]
t0 = time.time()
d1 = tool("describe_screen", {"ocr": True})
t_perc1 = (time.time()-t0)*1000
els = d1.get("elements", [])
ocr_els = [e for e in els if e.get("ocr")]
# 选第一个命中的 menu 文本(精确匹配,避免噪声项)
target = sys.argv[2] if len(sys.argv) > 2 else None
hit = None
for e in ocr_els:
    if target and e.get("text") == target: hit = e; break
    if not target and e.get("text") in MENU: hit = e; break
if not hit:
    print(f"FAIL: 无 menu 元素可点——ocr 元素 {[e.get('text') for e in ocr_els]}"); p.kill(); sys.exit(1)
cx, cy = hit["center"]
print(f"perceive#1: {t_perc1:.0f}ms, target='{hit['text']}' center=({cx},{cy}) conf={hit.get('ocr_conf')}")

tool("tap", {"x": cx, "y": cy})

# 轮询等待窗(t3 复核 flake 修复):裸 sleep(0.6) 单点采样赌横幅动画
# 时序——2 跑 1 败实证。改为轮询重感知:hit 反馈出现即提前退出,
# 超时 6s/至多 4 次采样仍未见才判 FAIL。横幅驻留约 2s(harness 行为),
# 轮询间隔 0.9s 保证驻留期内至少一次采样。
fb = []
t_perc2 = 0.0
attempts = 0
deadline = time.time() + 6.0
while time.time() < deadline and attempts < 4:
    attempts += 1
    t0 = time.time()
    d2 = tool("describe_screen", {"ocr": True})
    t_perc2 = (time.time()-t0)*1000
    fb = [e for e in d2.get("elements", []) if e.get("ocr") and e.get("text","").startswith("hit:")]
    if any(hit["text"] in e["text"] for e in fb):
        break
    time.sleep(0.9)
print(f"perceive#2: {t_perc2:.0f}ms x{attempts}attempt, feedback={[e['text'] for e in fb]}")
ok = any(hit["text"] in e["text"] for e in fb)
print(f"{'PASS' if ok else 'FAIL'}: 盲驾闭环{'——hit 反馈 OCR 再感知命中' if ok else '未检出'}")
p.kill()
sys.exit(0 if ok else 1)
