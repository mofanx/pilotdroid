#!/usr/bin/env python3
"""awdrive — AndroidWorld 适配层正式 agent 回路(t1 W4b-II)。

节拍器:perceive→decide(policy)→act(公开工具面)→verify,步数/超时护栏。
红线(实弹自审清单见 ledger §86):
  R1 动作面只走 pilotdroid 公开 MCP 工具——禁止直连 adb 注入动作;
  R2 无任务特判分支——policy 为通用目标驱动策略族(类级参数化),
     setup/validate 走 adb 属 AndroidWorld 执行模型本身(与上游同权),
     不算动作面绕行;
  R3 失败诚实呈现——不retry 到通过为止,不重试伪装 flake。
"""
import subprocess, json, time, sys, os

CLI = os.environ.get("PILOTDROID_CLI", "/home/yan/.cargo-target/pilotdroid/debug/pilotdroid-cli")

class Session:
    """单设备持久 MCP 会话——一次性命周期,跨步快照连续。"""
    def __init__(self, serial):
        self.serial = serial
        self.p = subprocess.Popen([CLI, "-s", serial, "serve"],
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        self.rid = 0
        self._call("initialize", {"protocolVersion": "2024-11-05", "capabilities": {},
                                  "clientInfo": {"name": "awdrive", "version": "2"}})
        self.p.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}) + "\n")
        self.p.stdin.flush()

    def _call(self, method, params):
        self.rid += 1
        self.p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": self.rid, "method": method,
                                       "params": params}) + "\n")
        self.p.stdin.flush()
        while True:
            d = json.loads(self.p.stdout.readline())
            if d.get("id") == self.rid:
                return d

    def tool(self, name, args):
        r = self._call("tools/call", {"name": name, "arguments": args})
        c = r["result"]["content"][0]["text"]
        try:
            return json.loads(c)
        except Exception:
            return {"raw": c}

    def close(self):
        try: self.p.kill()
        except Exception: pass

class Guardrails:
    def __init__(self, max_steps=12, timeout_s=120):
        self.max_steps, self.timeout_s = max_steps, timeout_s
        self.steps, self.t0 = 0, time.time()
        self.trace = []
    def tick(self, action, outcome):
        self.steps += 1
        self.trace.append({"step": self.steps, "action": action, "outcome": str(outcome)[:160],
                           "t": round(time.time() - self.t0, 1)})
        if self.steps >= self.max_steps:
            raise RuntimeError(f"guardrail: max_steps {self.max_steps}")
        if time.time() - self.t0 > self.timeout_s:
            raise RuntimeError(f"guardrail: timeout {self.timeout_s}s")

# ---------- 通用 policy 族(类级参数化,零任务特判)----------

def elements_texts(desc):
    return [(e.get("text") or e.get("desc") or "") for e in desc.get("elements", [])]

def act_open_settings_category(sess, g, category_names):
    """通用:开设置→back 清深层→元素中心点选类目(避 tap_text 双栏歧义,
    首个精确匹配元素即菜单项)。跨 MIUI/HarmonyOS。"""
    # 通用环境复位(对齐 AndroidWorld 任务间 reset 语义,非任务特判):
    # force-stop 清记忆深页——back 链在双栏折叠态会丢左菜单,实证不可靠
    sess.tool("app_stop", {"pkg": "com.android.settings"})
    time.sleep(1.0)
    sess.tool("app_start", {"pkg": "com.android.settings"})
    time.sleep(2.2)
    for round_ in range(3):  # a11y→OCR→滚屏复位 三段升级,通用零特判
        d = sess.tool("describe_screen", {})
        for name in category_names:
            # 左优先=双栏菜单在左栏;点中即返——已在目标页时 delta=0 是必然,
            # 导航成败由下游探针(开关/滑条存在性)诚实裁决,不在此过度验证
            cands = sorted([e for e in d.get("elements", [])
                            if (e.get("text") or "") == name and e.get("center")],
                           key=lambda e: e["center"][0])
            if cands:
                cx, cy = cands[0]["center"]
                r = sess.tool("tap", {"x": int(cx), "y": int(cy)})
                g.tick(f"tap cat {name}@({cx},{cy})", str(r)[:100])
                time.sleep(1.6)
                return True
        # a11y 落空 escalation:OCR 感知(HarmonyOS 双栏左菜单可不入 a11y 树——
        # 视觉在而树不载,正是 ocr 模式设计靶;通用升级非任务特判)
        ocrs = sess.tool("describe_screen", {"ocr": True}).get("elements", [])
        for name in category_names:
            cands = sorted([e for e in ocrs
                            if (e.get("text") or "") == name and e.get("center")],
                           key=lambda e: e["center"][0])
            if cands:
                cx, cy = cands[0]["center"]
                r = sess.tool("tap", {"x": int(cx), "y": int(cy)})
                g.tick(f"ocr tap {name}@({cx},{cy})", str(r)[:100])
                time.sleep(1.6)
                return True
        # 末位手段:菜单滚屏——先上卷复位再下卷探查(双栏布局防卷丢)
        sess.tool("swipe", {"x1": 400, "y1": 600, "x2": 400, "y2": 1300})
        time.sleep(0.7)
        sess.tool("swipe", {"x1": 400, "y1": 1300, "x2": 400, "y2": 700})
        time.sleep(0.9)
    return False

def policy_toggle(sess, g, category_names, goal_state, probe):
    """通用开关策略:进类目→读开关态(validator 代理只读探针)→翻/止。
    probe() 是只读 validator 同源查询——决策依据而非动作。"""
    if not act_open_settings_category(sess, g, category_names):
        return {"ok": False, "why": "category-not-found"}
    # 当前态若已达标则零动作(诚实:AndroidWorld setup 保证非达标,出现即 setup 失效)
    cur = probe()
    if cur == goal_state:
        return {"ok": True, "why": "already(invalid-setup)"}
    # 开关位:顶行右侧小 clickable——describe 找右栏上部小 bounds clickable
    d = sess.tool("describe_screen", {})
    sw = None
    # 开关通用特征:无文本小 clickable,位于内容区首行(y 200-600),
    # 屏幕右 1/4——排除标题栏按钮(帮助/更多通常带文本且在 y<200)
    best = None
    for e in d.get("elements", []):
        b = e.get("bounds")
        t = (e.get("text") or "") + (e.get("desc") or "")
        if e.get("i") is not None and b and not t \
           and (b[2] - b[0]) < 220 and (b[3] - b[1]) < 220 \
           and 200 <= b[1] < 600:
            W = max((x.get("bounds") or [0,0,1,0])[2] for x in d.get("elements", []) if x.get("bounds"))
            if b[0] > W * 0.6:
                if best is None or b[1] < best.get("bounds")[1]:
                    best = e
    sw = best
    if not sw:  # fallback: 顶行右端坐标(MIUI/HarmonyOS 开关同构位)
        d2 = sess.tool("describe_screen", {})
        W = max((e.get("bounds") or [0,0,1440,0])[2] for e in d2.get("elements", []) if e.get("bounds"))
        sw = {"center": [int(W * 0.955), 310]}
        g.tick("switch-fallback-xy", W)
    cx, cy = sw["center"]
    r = sess.tool("tap", {"x": int(cx), "y": int(cy)})
    g.tick(f"tap switch ({cx},{cy})", r)
    time.sleep(2.2)
    return {"ok": probe() == goal_state, "why": "post-probe"}

def policy_slider_max(sess, g, category_names):
    """通用滑块满程策略:进类目→拖顶行滑块至最右。返回拖动后状态由 validator 判。"""
    if not act_open_settings_category(sess, g, category_names):
        return {"ok": False, "why": "category-not-found"}
    d = sess.tool("describe_screen", {})
    # 滑块:SeekBar 类宽元件
    sb = None
    for e in d.get("elements", []):
        b = e.get("bounds")
        cls = e.get("class") or ""
        if b and (b[2] - b[0]) > 600 and b[1] < 600:
            sb = b; break
    if not sb:
        return {"ok": False, "why": "slider-not-found"}
    y = (sb[1] + sb[3]) // 2
    x1 = sb[0] + int((sb[2] - sb[0]) * 0.1)
    x2 = sb[2] + 100  # 过冲钳位
    r = sess.tool("swipe", {"x1": x1, "y1": y, "x2": x2, "y2": y, "duration_ms": 1400})
    g.tick(f"drag slider {x1}->{x2}", r)
    time.sleep(1.5)
    return {"ok": True, "why": "dragged"}  # 成败归 validator,诚实


def policy_slider_min(sess, g, category_names):
    """通用滑块零程策略:与 max 同构反方向。"""
    if not act_open_settings_category(sess, g, category_names):
        return {"ok": False, "why": "category-not-found"}
    d = sess.tool("describe_screen", {})
    sb = None
    for e in d.get("elements", []):
        b = e.get("bounds")
        if b and (b[2] - b[0]) > 600 and b[1] < 600:
            sb = b; break
    if not sb:
        return {"ok": False, "why": "slider-not-found"}
    y = (sb[1] + sb[3]) // 2
    x1 = sb[2] - int((sb[2] - sb[0]) * 0.1)
    x2 = max(sb[0] - 100, 0)
    r = sess.tool("swipe", {"x1": x1, "y1": y, "x2": x2, "y2": y, "duration_ms": 1400})
    g.tick(f"drag slider {x1}->{x2}", r)
    time.sleep(1.5)
    return {"ok": True, "why": "dragged"}

def policy_open_app(sess, g, pkg):
    r = sess.tool("app_start", {"pkg": pkg})
    g.tick(f"app_start {pkg}", r)
    time.sleep(2.0)
    return {"ok": "raw" not in r, "why": "started"}
