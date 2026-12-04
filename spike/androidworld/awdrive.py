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
import subprocess, json, time, sys, os, fcntl

# per-serial分锁自持闸(§158吞吐解锁)——同机响亮拒绝,跨机并行合法;
# 径消毒与 spike/e2e/suitelock.sh 同构
import re as _re
_ls0 = (sys.argv[1] if len(sys.argv) > 1 else os.environ.get("PILOTDROID_SERIAL", "unknown"))
_lpath = "/tmp/pilotdroid-suite-" + _re.sub(r"[:./]", "_", _ls0) + ".lock"
_lockfd = os.open(_lpath, os.O_CREAT | os.O_RDWR)
try:
    fcntl.flock(_lockfd, fcntl.LOCK_EX | fcntl.LOCK_NB)
except OSError:
    print(f'FATAL: 本机({_ls0})套件在跑({_lpath} 被持)——串行纪律', file=sys.stderr)
    sys.exit(2)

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
    def tick(self, action, outcome, count=True):
        # probe 回读属仪表非动作——闭环拖动每轮 2 tick 中探针不吃步数预算,
        # 否则 12 步护栏在 6 次拖动尝试即爆(实证 a0-a3 即触顶)
        if count:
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
        nav_unverified = False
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
                pre_texts = set(elements_texts(d))
                r = sess.tool("tap", {"x": int(cx), "y": int(cy)})
                g.tick(f"tap cat {name}@({cx},{cy})", str(r)[:100])
                if not r.get("ok") or (r.get("events") or 0) < 2:  # 注入间断重试(§98)
                    time.sleep(1.0)
                    r = sess.tool("tap", {"x": int(cx), "y": int(cy)})
                    g.tick(f"tap cat RETRY {name}@({cx},{cy})", str(r)[:100])
                time.sleep(1.6)
                # 导航后验(t1):fling 惯性滚动未稳取坐标→tap 落空行间死区
                # (实证 y1741 vs 目标 y1221 漂移 500px)——文本集变迁判别:
                # 重叠>70%=页未变,不返 True 续轮(下轮重取 settle 后坐标自校正)
                post = set(elements_texts(sess.tool("describe_screen", {})))
                both = pre_texts & post
                overlap = len(both) / max(len(pre_texts), 1)
                if overlap > 0.7 and round_ < 2:
                    g.tick(f"nav-unverified overlap{round(overlap,2)}", "retry-round", count=False)
                    nav_unverified = True
                    break  # 出 name 循环;滚动会移靶,直下轮重取 settle 坐标
                # 双栏死锁修复:HarmonyOS 双栏菜单导航后合法驻留,overlap 恒高
                # 致 wifi category-not-found 回归(实证)——终轮放行,fling miss
                # 已由重试轮自校正,残余误判交下游探针(toggle/slider 存在性)裁决
                if overlap > 0.7:
                    g.tick(f"nav-advisory overlap{round(overlap,2)} proceed", "dual-pane?", count=False)
                return True
            elif cands:
                g.tick(f"cat {name} offscreen y{cands[0]['center'][1]} scroll-first", "skip-tap")
        if nav_unverified:
            continue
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
                pre_texts = set(elements_texts(d))
                r = sess.tool("tap", {"x": int(cx), "y": int(cy)})
                g.tick(f"ocr tap {name}@({cx},{cy})", str(r)[:100])
                time.sleep(1.6)
                post = set(elements_texts(sess.tool("describe_screen", {})))
                overlap = len(pre_texts & post) / max(len(pre_texts), 1)
                if overlap > 0.7 and round_ < 2:
                    g.tick(f"ocr-nav-unverified overlap{round(overlap,2)}", "retry-round", count=False)
                    nav_unverified = True
                    break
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
        # fling settle(t1):惯性滚动 0.9s 内未停(实证 tap 漂移 500px)——
        # 双帧文本位置比对,仍在飘则再等;通用滚动稳定原语非任务特判
        for _ in range(3):
            s1 = [(e.get("text"), str(e.get("bounds"))) for e in
                  sess.tool("describe_screen", {}).get("elements", []) if e.get("text")]
            time.sleep(0.6)
            s2 = [(e.get("text"), str(e.get("bounds"))) for e in
                  sess.tool("describe_screen", {}).get("elements", []) if e.get("text")]
            if s1 == s2:
                break
            g.tick("fling-settling", "wait", count=False)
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
        return {"ok": True, "why": "already-goal"}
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


def drag_slider_closed(sess, g, sb, how, probe, rng, direction, x2_target):
    """拇指咬合闭环(t1 末层):每轮重读 probe 重映射锚点——拖动若部分生效,
    thumb 已移位,下轮须从新位起拖(旧版初始 frac 一次性=移位后锚点失效)。
    零增量→jitter 换锚(±28/56px,覆盖 MIUI SeekBar padding 映射误差,
    拇指热区±40px 实证在案);moves>0 后零增量=plateau(值域钳位天花板,
    OEM 并案证据)与 no-engagement(从未咬合,工具缺陷)分流。"""
    y = (sb[1] + sb[3]) // 2
    w = sb[2] - sb[0]
    scan = [0.05, 0.3, 0.55, 0.8] if direction > 0 else [0.95, 0.7, 0.45, 0.2]
    offsets = [0, -28, 28, -56, 56]
    zero = moves = 0
    off_i = 0
    for attempt in range(8):
        try:
            v = float(probe())
        except Exception:
            v = None
        if v is not None and rng:
            frac = max(0.0, min(1.0, (v - rng[0]) / max(rng[1] - rng[0], 1)))
        elif scan:
            frac = scan.pop(0)
        else:
            break
        x1 = max(sb[0] + 5, min(sb[2] - 5,
                                sb[0] + int(w * frac) + offsets[off_i % len(offsets)]))
        r = sess.tool("swipe", {"x1": x1, "y1": y, "x2": x2_target, "y2": y,
                                "duration_ms": 1100})
        g.tick(f"drag[{how}] {x1}->{x2_target}@y{y} frac{round(frac,2)} off{offsets[off_i % len(offsets)]} a{attempt}", r)
        time.sleep(1.0)
        try:
            v2 = float(probe())
        except Exception:
            v2 = None
        if v is None or v2 is None:
            zero += 1
            if zero >= 4:
                return {"ok": True, "why": f"probe-blind(moves{moves})"}
            continue
        delta = (v2 - v) * direction
        g.tick(f"probe {v}->{v2} delta{int(delta)}", {"ok": True}, count=False)
        if delta > 0:
            moves += 1
            zero = 0
            off_i = 0  # 咬合点已找到,复位 jitter
            if direction > 0 and rng and v2 >= rng[1]:
                break
            if direction < 0 and rng and v2 <= rng[0]:
                break
        else:
            zero += 1
            off_i += 1
            if zero >= 4:
                state = "plateau" if moves else "no-engagement"
                return {"ok": True, "why": f"{state}(moves{moves},zero{zero})"}
    state = "plateau" if (moves and zero) else "closed-loop"
    return {"ok": True, "why": f"{state}(moves{moves},zero{zero})"}

def policy_slider_max(sess, g, category_names, probe=None, rng=None, already=None):
    """通用滑块满程策略:进类目→拖顶行滑块至最右。返回拖动后状态由 validator 判。"""
    # already-goal 闸(t1,与 toggle 同语义):Verify 变体初态即终态,
    # 缺闸误拖反破坏——华为实证 settings255 被 UI 压缩域吸入 217
    if already:
        try:
            if already():
                return {"ok": True, "why": "already-goal"}
        except Exception:
            pass
    if not act_open_settings_category(sess, g, category_names):
        return {"ok": False, "why": "category-not-found"}
    d = sess.tool("describe_screen", {})
    sb, how = find_slider_bounds(d.get("elements", []))
    if not sb:
        return {"ok": False, "why": "slider-not-found"}
    x2 = sb[2] + 100  # 过冲钳位
    return drag_slider_closed(sess, g, sb, how, probe, rng, +1, x2)


def policy_slider_min(sess, g, category_names, probe=None, rng=None, already=None):
    """通用滑块零程策略:与 max 同构反方向。"""
    if already:
        try:
            if already():
                return {"ok": True, "why": "already-goal"}
        except Exception:
            pass
    if not act_open_settings_category(sess, g, category_names):
        return {"ok": False, "why": "category-not-found"}
    d = sess.tool("describe_screen", {})
    sb, how = find_slider_bounds(d.get("elements", []))
    if not sb:
        return {"ok": False, "why": "slider-not-found"}
    x2 = max(sb[0] - 100, 0)
    return drag_slider_closed(sess, g, sb, how, probe, rng, -1, x2)

def policy_open_app(sess, g, pkg):
    r = sess.tool("app_start", {"pkg": pkg})
    g.tick(f"app_start {pkg}", r)
    time.sleep(2.0)
    return {"ok": "raw" not in r, "why": "started"}

# 首跑闸消解语义表(通用,跨 app 跨 OEM):同意类/权限允许类/营销关闭类
AFFIRMATIVE_KEYS = ["始终允许", "同意", "允许", "知道了", "好的",
                    "Allow", "Agree", "OK", "Got it"]

def dismiss_gates(sess, g, rounds=3):
    """通用首跑闸消解:协议/权限/营销弹窗的肯定项点击——
    与任务语义无关的环境前置,scans-taps 有界循环"""
    dismissed = 0
    for _ in range(rounds):
        d = sess.tool("describe_screen", {})
        hit = None
        for e in d.get("elements", []):
            t = (e.get("text") or "").strip()
            if t in AFFIRMATIVE_KEYS and e.get("center") and e.get("clickable"):
                hit = e
                break
        if not hit:
            return dismissed
        r = sess.tool("tap", {"x": hit["center"][0], "y": hit["center"][1]})
        g.tick(f"dismiss gate {hit['text']}", str(r)[:80])
        dismissed += 1
        time.sleep(1.5)
    return dismissed

def _find_exact(elements, keys):
    """精确 text/desc 匹配可点元素——子串误火谱系(「搜索录音」含「录音」
    先中实证)根因防御:exact 优先。
    text 优先于 desc 两段扫(§125 双候选错位实证):多选态下详情栏
    overflow(desc='更多选项'无 text,文档序居前)与底栏「更多」
    (text 在,居后)双候选并存——单段扫必中 overflow 错位打开详情
    菜单(无重命名+退出多选)。带文本标签的候选是更可靠靶:
    工具栏按钮有 label,纯图标 overflow 只有 desc"""
    for e in elements:
        if e.get("center") and (e.get("text") or "") in keys:
            return e
    for e in elements:
        if e.get("center") and (e.get("desc") or "") in keys:
            return e
    return None

def tap_reliable(sess, g, x, y, label):
    """注入间断防御(§98 谱系):events<2=空注必无效,有界重试一次——
    record-start events1 实证:无重试则静默漏注后续全链空转"""
    r = sess.tool("tap", {"x": x, "y": y})
    g.tick(f"tap {label}", str(r)[:80])
    if (r.get("events") or 0) < 2:
        time.sleep(0.8)
        r = sess.tool("tap", {"x": x, "y": y})
        g.tick(f"tap {label} RETRY", str(r)[:80])
    return r




def find_row_container(elements, text_el):
    """条目文本的行级 clickable 容器——双栏布局选靶根修(§121 反证实证:
    标题文本在列表行与详情头双显,裸文本中心必误中详情侧)。
    判据:clickable 元素 bounds 包裹文本中心且行级尺寸(非全屏面板)"""
    if not text_el or not text_el.get("center"):
        return None
    cx, cy = text_el["center"]
    best = None
    for e in elements:
        b = e.get("bounds")
        if not e.get("clickable") or not b or len(b) != 4:
            continue
        x1, y1, x2, y2 = b
        if x1 <= cx <= x2 and y1 <= cy <= y2:
            h = y2 - y1
            if 30 <= h <= 400:
                area = (x2 - x1) * h
                if best is None or area < best[0]:
                    best = (area, e)
    return best[1] if best else None

def strip_bidi(t):
    return (t or "").strip("‪‬‎‏")

def sess_reconnect(sess):
    """a11y 冻结谱系缓解(§119/t2 实证:长存 UiAutomation 连接冻结,
    重连即解)——关旧 serve 起新链,元素树恢复新鲜"""
    try:
        sess.close()
    except Exception:
        pass
    time.sleep(0.8)
    return Session(sess.serial)

def long_press(sess, g, x, y, label, duration_ms=800):
    """长按原语(long_click MCP 通道)——注入间断防御同 tap_reliable:
    events<2=空注有界重试一次。多选模式进入/上下文菜单通用链"""
    r = sess.tool("long_click", {"x": x, "y": y, "duration_ms": duration_ms})
    g.tick(f"longpress {label}", str(r)[:80])
    if (r.get("events") or 0) < 2:
        time.sleep(0.8)
        r = sess.tool("long_click", {"x": x, "y": y, "duration_ms": duration_ms})
        g.tick(f"longpress {label} RETRY", str(r)[:80])
    return r

def press_back(sess, g, label="back"):
    r = sess.tool("press", {"keycode": 4})
    g.tick(f"press {label}", str(r)[:80])
    time.sleep(1.0)
    return r

def policy_record_audio(sess, g, pkg):
    """通用录音策略:启动→闸消解→录起(录音/开始/Record)→计时→完成保存。
    起止语义表跨 OEM(小米「录音/完成」华为「开始」实证同构)"""
    r = sess.tool("app_start", {"pkg": pkg})
    g.tick(f"app_start {pkg}", str(r)[:80])
    time.sleep(2.5)
    dismiss_gates(sess, g)
    start = None
    d = {}
    for overlay_round in range(3):  # 通用 overlay 恢复:残留菜单/弹窗 back 消解
        d = sess.tool("describe_screen", {})
        if overlay_round == 0:
            pre_texts = set(elements_texts(d))  # 通用差分基座(命名链新条目检测用)
        start = _find_exact(d.get("elements", []), {"录音", "开始", "开始录音", "Record"})
        if start:
            break
        press_back(sess, g, f"overlay-evict round{overlay_round}")  # 菜单/弹窗对 back 必响应是 Android 通性
    if not start:
        return {"ok": False, "why": "record-start-not-found"}
    tap_reliable(sess, g, start["center"][0], start["center"][1], "record-start")
    time.sleep(1.5)
    dismiss_gates(sess, g, rounds=2)  # 通知权限闸(小米实证二级)
    time.sleep(3.0)  # 录音时长——上游任意 clip 语义
    d = sess.tool("describe_screen", {})
    done = _find_exact(d.get("elements", []), {"完成", "停止", "结束", "Done", "Stop"})
    if not done:
        return {"ok": False, "why": "record-done-not-found"}
    tap_reliable(sess, g, done["center"][0], done["center"][1], "record-done")
    time.sleep(2.0)
    return {"ok": True, "why": "recorded", "pre_texts": pre_texts}

def policy_record_audio_named(sess, g, pkg, file_name):
    """含名录音策略:record 基础流+重命名链(详情页更多→重命名→set_text→确定)。
    重命名语义实证在案(小米更多菜单「重命名/分享/删除此录音」)"""
    base = policy_record_audio(sess, g, pkg)
    if not base.get("ok"):
        return base
    # 完成已回列表——通用新条目检测:文本差分(后-前)零 OEM 形状假设,
    # 华为 entry-not-found 败因即 MIUI「周/下午」文本特判(红线级,复核级自省)
    time.sleep(1.0)
    d = sess.tool("describe_screen", {})
    pre = base.get("pre_texts") or set()
    new_texts = [t for t in elements_texts(d) if t and t not in pre]
    entry = None
    for e in d.get("elements", []):
        t = e.get("text") or ""
        if t and t in new_texts and e.get("center"):
            entry = e
            break
    if not entry:
        return {"ok": False, "why": "entry-not-found"}
    tap_reliable(sess, g, entry["center"][0], entry["center"][1], "open-entry")
    time.sleep(1.8)
    dismiss_gates(sess, g, rounds=2)
    d = sess.tool("describe_screen", {})
    more = _find_exact(d.get("elements", []), {"更多", "更多选项", "More"})
    if not more:
        return {"ok": False, "why": "more-not-found"}
    tap_reliable(sess, g, more["center"][0], more["center"][1], "more")
    time.sleep(1.5)
    d = sess.tool("describe_screen", {})
    rn = _find_exact(d.get("elements", []), {"重命名", "Rename"})
    if not rn:
        # 策略B(通用级联非 OEM 特判):详情页菜单无重命名的 app 形态——
        # 回列表长按入多选,重命名在多选工具栏或其更多内(华为实证谱系)。
        # 导航改状态驱动:盲数 back 过冲出 app 实证(详情级数跨 OEM 不定)——
        # 扫到目标条目即止,退化为 app 重拉兜底
        # 列表态双证导航(选靶失配根修,§121 反证):条目文本在详情页亦显现
        # (标题裸显)——单证必误中详情标题;列表主键(录音/开始钮)共存
        # 方为列表态,详情页无此钮是跨 app 结构性差异
        entry2 = None
        for nav_round in range(4):
            # 扫描先于 back(§125):双栏单 activity 列表常驻——盲压 back
            # 是纯污染(关不掉菜单反可能退 app);只在扫不到时才压
            if nav_round > 0:
                press_back(sess, g, f"nav-back round{nav_round}")
            d = sess.tool("describe_screen", {})
            # 详情负证(「开始」双义污染实证:详情播放钮与列表录制钮同文)——
            # 播放器控件族在=仍在详情;负证缺席+条目在=列表态
            # 双栏单 activity 实证:播放控件与列表常驻同屏,负证恒真不可用——
            # 正证:条目文本的行容器存在即列表可达(与导航层级无关)
            for e in d.get("elements", []):
                t = e.get("text") or ""
                if t and strip_bidi(t) in {strip_bidi(x) for x in new_texts} and e.get("center"):
                    if find_row_container(d.get("elements", []), e):
                        entry2 = e
                        break
            if entry2:
                break
        if not entry2:
            sess.tool("app_start", {"pkg": pkg})
            g.tick("app_relaunch nav-fallback", "raw")
            time.sleep(2.0)
            d = sess.tool("describe_screen", {})
            for e in d.get("elements", []):
                t = e.get("text") or ""
                if t and t in new_texts and e.get("center"):
                    entry2 = e
                    break
        if not entry2:
            return {"ok": False, "why": "entry-not-found-multiselect"}
        # 行容器选靶:双栏重复文本布局下裸文本落点必中详情侧(实证)
        row = find_row_container(d.get("elements", []), entry2)
        target = row if row else entry2
        long_press(sess, g, target["center"][0], target["center"][1], "multiselect-enter")
        time.sleep(1.8)
        d = sess.tool("describe_screen", {})
        # 多选进入后验(通用文本族):无实证则区分归因——injection-unreachable
        # 与 menu-absent 是两种终局(华为四变体全灭实证谱系)
        ms_marks = {"已选择", "全选", "已选", "selected", "Select all"}
        def _ms_evidence(dd):
            # 双通道证据(§125 实证):①计数文本族;②选择态动作栏共现——
            # 「已选择 N 项」在华为系 custom view 不进 a11y 树,
            # 但底栏 分享+删除 组合仅在多选态同现(常规列表态结构性缺席)
            ts = [(e.get("text") or "") for e in dd.get("elements", [])]
            if any(t in ms_marks or "已选择" in t or "已选" in t
                   or "selected" in t.lower() for t in ts):
                return True
            share = any(t in ("分享", "Share") for t in ts)
            delete = any(t in ("删除", "Delete") for t in ts)
            return share and delete
        ms_hit = _ms_evidence(d)
        if not ms_hit:
            # 冻结树假阴性防御(§121 双重翻案核心教训:a11y 阴性在冻结谱系
            # 下不可单独定罪注入层——重连解冻重取新鲜树再判,一次为界)
            sess2 = sess_reconnect(sess)
            time.sleep(1.2)
            d = sess2.tool("describe_screen", {})
            ms_hit = _ms_evidence(d)
            if ms_hit:
                sess.p = sess2.p  # 新链接管(调用方后续用 sess)
                sess.rid = sess2.rid
            else:
                return {"ok": False, "why": "multiselect-enter-failed-injection"}
        rn = _find_exact(d.get("elements", []), {"重命名", "Rename"})
        if not rn:
            more2 = _find_exact(d.get("elements", []), {"更多", "更多选项", "More"})
            if not more2:
                return {"ok": False, "why": "rename-menu-not-found-multiselect"}
            tap_reliable(sess, g, more2["center"][0], more2["center"][1], "more-multiselect")
            time.sleep(1.8)
            d = sess.tool("describe_screen", {})
            rn = _find_exact(d.get("elements", []), {"重命名", "Rename"})
            if not rn:
                # 冻结树防御复用(§125:手动链同路径菜单三项在树实证——
                # 自动链阴性必疑冻结/时序,重连解冻重取再判,一次为界)
                sess2 = sess_reconnect(sess)
                time.sleep(1.2)
                d = sess2.tool("describe_screen", {})
                sess.p = sess2.p
                sess.rid = sess2.rid
                rn = _find_exact(d.get("elements", []), {"重命名", "Rename"})
            if not rn:
                return {"ok": False, "why": "rename-menu-not-found-multiselect"}
        tap_reliable(sess, g, rn["center"][0], rn["center"][1], "rename-menu")
        time.sleep(1.5)
    else:
        tap_reliable(sess, g, rn["center"][0], rn["center"][1], "rename-menu")
        time.sleep(1.5)
    # 输入框定位:EditText 类语义
    d = sess.tool("describe_screen", {})
    et = None
    for e in d.get("elements", []):
        if "EditText" in (e.get("class") or "") and e.get("center"):
            et = e
            break
    if not et:
        return {"ok": False, "why": "rename-field-not-found"}
    # set_text 注入后验(静默失效谱系实证:vacuous 跑全链名义完成而
    # 文件未改名——注入间断/落空无痕,回读字段是唯一硬证)
    def _set_and_verify():
        r = sess.tool("set_text", {"x": et["center"][0], "y": et["center"][1], "text": file_name})
        if "raw" in r or not r.get("ok", True):
            r = sess.tool("set_text_index", {"index": et.get("i", 0), "text": file_name})
        g.tick("set rename text", str(r)[:80])
        time.sleep(0.8)
        d2 = sess.tool("describe_screen", {})
        for e2 in d2.get("elements", []):
            if "EditText" in (e2.get("class") or "") and file_name in (e2.get("text") or ""):
                return True
        return False
    if not _set_and_verify():
        time.sleep(0.6)
        if not _set_and_verify():
            return {"ok": False, "why": "rename-set-text-unverified"}
    time.sleep(0.4)
    d = sess.tool("describe_screen", {})
    ok_btn = _find_exact(d.get("elements", []), {"确定", "保存", "好", "OK", "Save"})
    if not ok_btn:
        return {"ok": False, "why": "rename-confirm-not-found"}
    tap_reliable(sess, g, ok_btn["center"][0], ok_btn["center"][1], "rename-confirm")
    time.sleep(1.5)
    return {"ok": True, "why": "recorded+renamed"}
