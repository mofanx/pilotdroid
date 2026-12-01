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
        # 通用类目匹配:精确→互含模糊(跨 OEM 文本异形——MIUI「显示与亮度」vs
        # 任务表「显示和亮度/显示」实证谱系;非任务特判是匹配器泛化)
        def cat_match(text, name):
            t = (text or "").strip()
            return t == name or (len(t) >= 2 and len(name) >= 2
                                 and (t in name or name in t))
        allb = [e.get("bounds") for e in d.get("elements", []) if e.get("bounds")]
        scrW = max((b[2] for b in allb), default=1440)
        scrH = max((b[3] for b in allb), default=2400)
        for name in category_names:
            # 左优先=双栏菜单在左栏;点中即返——已在目标页时 delta=0 是必然,
            # 导航成败由下游探针(开关/滑条存在性)诚实裁决,不在此过度验证
            cands = sorted([e for e in d.get("elements", [])
                            if cat_match(e.get("text"), name) and e.get("center")],
                           key=lambda e: (0 if (e.get("text") or "") == name else 1, e["center"][0]))
            # §103:出屏元素(tree 载而视觉不载)禁 tap——钳位击 y3195 底缘必落空
            # 致"nav 未发生伪 dragged"全链假拖,交滚屏轮带上屏后次轮再击
            if cands and cands[0]["center"][1] < scrH - 160:
                # 坐标钳屏:折缘元素中心可出屏(MIUI 显示与亮度 center y3241>3200 实证)
                cx = min(max(cands[0]["center"][0], 5), scrW - 5)
                cy = min(max(cands[0]["center"][1], 5), scrH - 5)
                r = sess.tool("tap", {"x": int(cx), "y": int(cy)})
                g.tick(f"tap cat {name}@({cx},{cy})", str(r)[:100])
                if not r.get("ok") or (r.get("events") or 0) < 2:  # 注入间断重试(§98)
                    time.sleep(1.0)
                    r = sess.tool("tap", {"x": int(cx), "y": int(cy)})
                    g.tick(f"tap cat RETRY {name}@({cx},{cy})", str(r)[:100])
                time.sleep(1.6)
                return True
            elif cands:
                g.tick(f"cat {name} offscreen y{cands[0]['center'][1]} scroll-first", "skip-tap")
        # a11y 落空 escalation:OCR 感知(HarmonyOS 双栏左菜单可不入 a11y 树——
        # 视觉在而树不载,正是 ocr 模式设计靶;通用升级非任务特判)
        ocrs = sess.tool("describe_screen", {"ocr": True}).get("elements", [])
        for name in category_names:
            cands = sorted([e for e in ocrs
                            if cat_match(e.get("text"), name) and e.get("center")],
                           key=lambda e: (0 if (e.get("text") or "") == name else 1, e["center"][0]))
            sH2 = max((b[3] for b in allb), default=2400)
            if cands and cands[0]["center"][1] < sH2 - 160:
                cx, cy = cands[0]["center"]
                r = sess.tool("tap", {"x": int(cx), "y": int(cy)})
                g.tick(f"ocr tap {name}@({cx},{cy})", str(r)[:100])
                time.sleep(1.6)
                return True
            elif cands:
                g.tick(f"ocr cat {name} offscreen scroll-first", "skip-tap")
        # 末位手段:菜单滚屏——先上卷复位再下卷探查(双栏布局防卷丢);
        # 屏幕相对几何(3200 高竖屏原硬编码覆盖率不足实证)+留痕观测
        allb2 = [e.get("bounds") for e in d.get("elements", []) if e.get("bounds")]
        sW = max((b[2] for b in allb2), default=1440)
        sH = max((b[3] for b in allb2), default=2400)
        # sx=0.2W:双栏横屏须落左栏菜单内(栏界≈0.4W,0.4W 实证击栏缝滚错栏——
        # 首轮修复自作聪明回归案例),竖屏单栏任意 x 皆可——0.2W 双态恒安
        sx = int(sW * 0.2)
        sess.tool("swipe", {"x1": sx, "y1": int(sH*0.3), "x2": sx, "y2": int(sH*0.65), "duration_ms": 350})
        time.sleep(0.7)
        sess.tool("swipe", {"x1": sx, "y1": int(sH*0.7), "x2": sx, "y2": int(sH*0.3), "duration_ms": 350})
        g.tick(f"scroll round{round_} H{sH}", "swipe-reset+probe")
        time.sleep(0.9)
    return False


# toggle 类家族别名表(§92 蓝本):跨 OEM 开关控件语义——
# Switch=AOSP 标准;CheckBox=MIUI 系设置页实际用类(实证 wlan 页);
# ToggleButton/SwitchCompat(含 Switch 子串天然覆盖);SlidingButton=MIUI 定制遗留
TOGGLE_CLASSES = ("Switch", "CheckBox", "ToggleButton", "SlidingButton")

def find_toggle(elements):
    """通用开关定位:类语义优先(§92 蓝本——与 find_slider_bounds 同构修法),
    几何兜底降级。返回 (element, how) 或 (None, reason)。零任务特判。"""
    fam = [e for e in elements
           if any(c in (e.get("class") or "") for c in TOGGLE_CLASSES)
           and e.get("center") and e.get("bounds")]
    if fam:
        # HarmonyOS 双 Switch 结构(v0.14.0 notes 在案):整行容器 clickable=false
        # +真 hitbox 小 clickable——clickable 过滤为先,最上+面积小者优
        clickable = [e for e in fam if e.get("clickable")]
        pool = clickable or fam
        pool.sort(key=lambda e: (e["bounds"][1],
                                 (e["bounds"][2]-e["bounds"][0])*(e["bounds"][3]-e["bounds"][1])))
        return pool[0], "cls-alias" + ("" if clickable else "-noclick")
    return None, "no-class-hit"

def policy_toggle(sess, g, category_names, goal_state, probe):
    """通用开关策略:进类目→读开关态(validator 代理只读探针)→翻/止。
    probe() 是只读 validator 同源查询——决策依据而非动作。"""
    if not act_open_settings_category(sess, g, category_names):
        return {"ok": False, "why": "category-not-found"}
    # 当前态若已达标则零动作(诚实:AndroidWorld setup 保证非达标,出现即 setup 失效)
    cur = probe()
    if cur == goal_state:
        return {"ok": True, "why": "already(invalid-setup)"}
    d = sess.tool("describe_screen", {})
    els = d.get("elements", [])
    # 一级:类家族别名表(跨 OEM 语义,§92 蓝本)
    sw, how = find_toggle(els)
    if not sw:
        # 二级几何兜底:无文本小 clickable 内容首行右侧。
        # y 窗 200-600→200-750 容差判决(§92:y620 出窗 20px 硬截断漏检——
        # 软化为宽窗+取最上,误收风险由一级类过滤已拦截大部分场景对冲)
        best = None
        for e in els:
            b = e.get("bounds")
            t = (e.get("text") or "") + (e.get("desc") or "")
            if e.get("i") is not None and b and not t \
               and (b[2] - b[0]) < 220 and (b[3] - b[1]) < 220 \
               and 200 <= b[1] < 750:
                W = max((x.get("bounds") or [0,0,1,0])[2] for x in els if x.get("bounds"))
                if b[0] > W * 0.6:
                    if best is None or b[1] < best.get("bounds")[1]:
                        best = e
        sw = best
        how = "geo-fallback" if sw else "none"
    if not sw:  # 末位:盲坐标——低置信留痕(已知 MIUI 击标题栏风险在案)
        W = max((e.get("bounds") or [0,0,1440,0])[2] for e in els if e.get("bounds"))
        sw = {"center": [int(W * 0.955), 310]}
        how = "blind-xy-lowconf"
        g.tick("switch-fallback-xy", W)
    cx, cy = sw["center"]
    r = sess.tool("tap", {"x": int(cx), "y": int(cy)})
    g.tick(f"tap switch[{how}] ({cx},{cy})", r)
    # 注入间断重试(§98 判决:转换/渲染繁忙窗系统层丢事件跨 OEM 低频)——
    # events<2 或 ok:false 重试一次,诚实留痕不粉饰
    if not r.get("ok") or (r.get("events") or 0) < 2:
        time.sleep(1.0)
        r2 = sess.tool("tap", {"x": int(cx), "y": int(cy)})
        g.tick(f"tap switch RETRY[{how}] ({cx},{cy})", r2)
    time.sleep(2.2)
    return {"ok": probe() == goal_state, "why": "post-probe"}


def _degenerate(b):
    """退化 bounds 判定(§109):a11y clip-to-display 对纯出屏元素产空交矩形
    (y1>屏高且 y2 钳屏高→倒序;实证 12/12 稳定)——退化元素永非交互靶,
    消费面统跳。零面积同框。"""
    return b[2] <= b[0] or b[3] <= b[1]

def find_slider_bounds(elements):
    elements = [e for e in elements
                if e.get("bounds") and not _degenerate(e["bounds"])]
    """通用滑条定位:SeekBar 类过滤优先(接线 cls 判别式——
    文档序首个宽元素=祖先容器误阳性,t3 复核翻案实证);
    兜底=宽元素中面积最小者(容器恒大于真滑条)。零任务特判。"""
    # §103:SeekBar 类语义不受 y<600 约束——MIUI 显示页滑条在 y2108,
    # 先验几何窗把它滤掉致误判"a11y 无 SeekBar"(错位探测伪证翻案)。
    # 多滑条页取最顶(类目页首条即目标)。y 窗仅约束无语义兜底路。
    seek = sorted(
        [e for e in elements
         if "SeekBar" in (e.get("class") or "") and e.get("bounds")],
        key=lambda e: e["bounds"][1])
    if seek:
        return seek[0]["bounds"], "cls-seekbar"
    wide = [e for e in elements
            if e.get("bounds") and (e["bounds"][2] - e["bounds"][0]) > 600
            and e["bounds"][1] < 600]
    if not wide:
        return None, "none"
    smallest = min(wide, key=lambda e: (e["bounds"][2] - e["bounds"][0])
                                       * (e["bounds"][3] - e["bounds"][1]))
    return smallest["bounds"], "area-min-fallback"

def policy_slider_max(sess, g, category_names, probe=None, rng=None):
    """通用滑块满程策略:进类目→拖顶行滑块至最右。返回拖动后状态由 validator 判。"""
    if not act_open_settings_category(sess, g, category_names):
        return {"ok": False, "why": "category-not-found"}
    d = sess.tool("describe_screen", {})
    sb, how = find_slider_bounds(d.get("elements", []))
    if not sb:
        return {"ok": False, "why": "slider-not-found"}
    y = (sb[1] + sb[3]) // 2
    w = sb[2] - sb[0]
    x2 = sb[2] + 100  # 过冲钳位
    if probe and rng:
        try:
            v = float(probe())  # §103:MIUI 滑条仅拇指热区咬合(±40p),值映射精确位
            fracs = [max(0.0, min(1.0, (v - rng[0]) / max(rng[1] - rng[0], 1)))]
        except Exception:
            fracs = []
    else:
        fracs = []
    fracs += [f for f in (0.05, 0.3, 0.55, 0.8) if f not in fracs][:3 - len(fracs) + 1]
    for frac in fracs[:3]:
        x1 = sb[0] + int(w * frac)
        r = sess.tool("swipe", {"x1": x1, "y1": y, "x2": x2, "y2": y, "duration_ms": 1100})
        g.tick(f"drag slider[{how}] {x1}->{x2}@y{y} bounds{sb} frac{round(frac,2)}", r)
        time.sleep(0.9)
    time.sleep(0.8)
    return {"ok": True, "why": "dragged"}  # 成败归 validator,诚实


def policy_slider_min(sess, g, category_names, probe=None, rng=None):
    """通用滑块零程策略:与 max 同构反方向。"""
    if not act_open_settings_category(sess, g, category_names):
        return {"ok": False, "why": "category-not-found"}
    d = sess.tool("describe_screen", {})
    sb, how = find_slider_bounds(d.get("elements", []))
    if not sb:
        return {"ok": False, "why": "slider-not-found"}
    y = (sb[1] + sb[3]) // 2
    w = sb[2] - sb[0]
    x2 = max(sb[0] - 100, 0)
    if probe and rng:
        try:
            v = float(probe())
            fracs = [max(0.0, min(1.0, (v - rng[0]) / max(rng[1] - rng[0], 1)))]
        except Exception:
            fracs = []
    else:
        fracs = []
    fracs += [f for f in (0.95, 0.7, 0.45, 0.2) if f not in fracs][:3 - len(fracs) + 1]
    for frac in fracs[:3]:
        x1 = sb[0] + int(w * frac)
        r = sess.tool("swipe", {"x1": x1, "y1": y, "x2": x2, "y2": y, "duration_ms": 1100})
        g.tick(f"drag slider[{how}] {x1}->{x2}@y{y} bounds{sb} frac{round(frac,2)}", r)
        time.sleep(0.9)
    time.sleep(0.8)
    return {"ok": True, "why": "dragged"}

def policy_open_app(sess, g, pkg):
    r = sess.tool("app_start", {"pkg": pkg})
    g.tick(f"app_start {pkg}", r)
    time.sleep(2.0)
    return {"ok": "raw" not in r, "why": "started"}
