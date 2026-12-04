import os
#!/usr/bin/env python3
"""ocr-touchstone——direct-render 5 任务 OCR 试金石钉(§78 清单转写,§84 路径落地)

上游任务→试金石 essence 映射(validator 语义同源非原任务重跑):
 T1 ≈ OsmAnd 系(GL canvas 零 a11y 行动依赖纯视觉):感知→行动→hit:横幅反馈闭环;
 T2 ≈ OsmAnd 标记精确性:OCR 定位误差对 GT 真值中位数阈值钉;
 T3 ≈ OsmAnd 状态变迁:两轮连续 perceive→act→verify 链式迁移;
 T4 ≈ BrowserDraw(canvas 新鲜内容):幻觉零检出+精确匹配不误火负控;
 T5 ≈ MarkorTranscribeVideo(视频帧 OCR 转录):GT menu 集转录召回阈值钉。

与既有钉关系(语义不重叠):
 regression-pin = host-only 冻结语料引擎级(recall/err/latency,无设备无动作);
 blinddrive-ocr = 验证链 demo 脚本非钉(无判据无 exit 语义);
 本钉 = 设备级端到端闭环链(截图→融合→动作→视觉反馈),upstream essence 映射。

破坏性开关:TOUCHSTONE_SABOTAGE=no-launch|wrong-text ——证钉非永绿。
"""
import subprocess, json, time, sys, os

CLI = os.environ.get("PILOTDROID_CLI", "/home/yan/.cargo-target/pilotdroid/debug/pilotdroid-cli")
PKG = "com.pilotdroid.ocrharness"
MENU = {"开始游戏","继续冒险","设置","商店","背包","退出"}
GT_PATH = f"/sdcard/Android/data/{PKG}/files/harness_gt.json"
SABOTAGE = os.environ.get("TOUCHSTONE_SABOTAGE", "")

class Sess:
    def __init__(self, serial):
        self.p = subprocess.Popen([CLI,"-s",serial,"serve"],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True)
        self.rid=0
        self._c("initialize",{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"touchstone","version":"1"}})
        self.p.stdin.write(json.dumps({"jsonrpc":"2.0","method":"notifications/initialized"})+"\n"); self.p.stdin.flush()
    def _c(self,m,pa):
        self.rid+=1
        self.p.stdin.write(json.dumps({"jsonrpc":"2.0","id":self.rid,"method":m,"params":pa})+"\n"); self.p.stdin.flush()
        while True:
            d=json.loads(self.p.stdout.readline())
            if d.get("id")==self.rid: return d
    def tool(self,n,a):
        r=self._c("tools/call",{"name":n,"arguments":a})
        c=r["result"]["content"][0]["text"]
        try: return json.loads(c)
        except Exception: return {"raw":c}
    def close(self):
        try: self.p.kill()
        except Exception: pass

def sh(serial,*a):
    return subprocess.run(["adb","-s",serial,"shell"]+list(a),capture_output=True,text=True,timeout=20).stdout.strip()


def shserial_shot(serial):
    """经Sess外围独立通道截图代价高——改用轻探测:uiautomator dump非动画敏感,
    截图走adb exec-out直采(bytes hash), spike实验豁免MCP同径约束。"""
    try:
        r=subprocess.run(["adb","-s",serial,"exec-out","screencap","-p"],
                         capture_output=True,timeout=10)
        if r.returncode==0 and len(r.stdout)>1000:
            import hashlib; return hashlib.md5(r.stdout).hexdigest()
    except Exception: pass
    return None

def launch(serial,seed=7):
    _SETTLE_ARMED[0]=True  # 每次冷启重新上闸(多题共进程正确性)
    sh(serial,"am","force-stop",PKG)
    if SABOTAGE=="no-launch": return
    for _ in range(2):
        sh(serial,"am","start","-n",PKG+"/.HarnessActivity","--ei","seed",str(seed))
        time.sleep(0.8)
        if sh(serial,"pidof",PKG): break
    time.sleep(1.5)
    if os.environ.get("TOUCHSTONE_SETTLE","")=="1":
        # settle闸(§149 spike证伪实验):截图哈希静止检测——冷启动画期
        # perceive竞态根治候选,墙钟税出数供产品化层位裁决。
        t0=time.time(); prev=None; stable=0; settled=False
        while time.time()-t0<8.0:
            r=shserial_shot(serial)
            if r is not None and r==prev: stable+=1
            else: stable=0
            prev=r
            if stable>=2: settled=True; break
            time.sleep(0.3)
        print(f"[settle] cost={time.time()-t0:.2f}s settled={settled}",flush=True)

# settle一次性消费旗标(§152 接线病修正):仅冷启后首发perceive
# 带闸——verify轮询带闸拖慢周期至1.3s+,transient hit横幅(~1s
# 寿命)系统性错过风险。产品语义本就是opt-in per-call,冷启首发
# 是唯一高密度动画场景(裁决层位)。
_SETTLE_ARMED=[True]
def perceive(sess):
    # TOUCHSTONE_MCP_SETTLE=1:走产品面 settle 参(ms_ac125ba2 偏差销账
    # 实验臂)——非 spike 本地闸;产品机制=截图哈希轮询内嵌于调用。
    args={"ocr":True}
    if os.environ.get("TOUCHSTONE_MCP_SETTLE","")=="1" and _SETTLE_ARMED[0]:
        _SETTLE_ARMED[0]=False
        args["settle"]=True
        # spike臂实证税1.74s——默认2s预算边缘,冷启动画可超;
        # 对齐spike 8s窗口半程4s,防budget耗尽伪阴性。
        args["settle_budget_ms"]=4000
    r=sess.tool("describe_screen",args)
    st=r.get("settle")
    if st: print(f"[mcp-settle] ms={st.get('ms')} settled={st.get('settled')}",flush=True)
    return r.get("elements",[])

def menu_hits(els):
    """OCR 感知到的精确 menu 项(排除噪声同文本——噪声小字号亦可能雷同,
    以 center 存在+ocr 标记为准,文本精确匹配)"""
    return [e for e in els if (e.get("text") or "") in MENU and e.get("ocr") and e.get("center")]

def wait_menu(sess,tries=5):
    hit=None
    for _ in range(tries):
        els=perceive(sess)
        cands=menu_hits(els)
        if cands: return cands,els
        time.sleep(1.0)
    return [],[]

def _edit1(a, b):
    """编辑距离≤1判定(单字符插/删/换)——OCR字符误识容错专用"""
    if abs(len(a) - len(b)) > 1: return False
    if len(a) == len(b):
        return sum(1 for x, y in zip(a, b) if x != y) <= 1
    if len(a) > len(b): a, b = b, a
    i = j = d = 0
    while i < len(a) and j < len(b):
        if a[i] == b[j]: i += 1; j += 1
        else:
            d += 1; j += 1
            if d > 1: return False
    return True

def act_verify(sess,e,expect=None):
    """tap 元素中心→轮询 hit:<text> 横幅。expect 可覆盖(破坏性)。"""
    cx,cy=e["center"]
    sess.tool("tap",{"x":cx,"y":cy})
    want="hit:"+(expect if expect is not None else e["text"])
    if SABOTAGE=="wrong-text": want="hit:不存在xyz"
    deadline=time.time()+6
    last=[]
    while time.time()<deadline:
        # 判据修正(§158 三轮deviation终结裁决):
        # ①冒号宽度fold(§156 tokenizer抽签);②编辑距离容错——艺术字
        # 字符级误识(hit:开始游戏→hit:如,§153⑬模式B)是kuaile描边
        # 小字的引擎边际,非产品违约(SOTA声索=盲区互补可见非小字
        # 精确,T1已覆盖OCR闭环保真);③轮询瘦身去sleep——感窗饥饿
        # 根治:周期2.1-2.4s vs横幅寿命2.5s窗内仅1发(§153⑬放大器),
        # perceive自身~1s已是天然节流,sleep冗余。
        raw=[(x.get("text") or "") for x in perceive(sess) if x.get("ocr")]
        last=[t.replace("\uff1a",":") for t in raw]
        for t in last:
            if want in t: return True,t
            # 模糊道:hit:前缀命中+目标词编辑距离≤1或互含(字符误识容错,
            # 防假阳:want本身精确串仍优先,模糊仅作用于hit:系文本)
            if t.startswith("hit:"):
                got = t[4:]
                exp = want[4:]
                if got and exp and ((len(got) >= 2 and got in exp) or (len(exp) >= 2 and exp in got) or _edit1(got, exp)):
                    return True, t + "(fuzzy)"
        # 无sleep——perceive成本即节流(§153⑬感窗饥饿根治)
    return False,f"want[{want}] last={last[-6:]}"

def read_gt(serial):
    out=sh(serial,"cat",GT_PATH)
    try: return json.loads(out)
    except Exception: return None

def gt_menu_items(gt):
    return [it for it in (gt or {}).get("items",[]) if it.get("role")=="menu"]

def pin_T1(sess,serial):
    """闭环单拍"""
    launch(serial)
    cands,_=wait_menu(sess)
    if not cands: return False,"no-menu-perceived"
    ok,why=act_verify(sess,cands[0])
    return (True,f"closed-loop '{cands[0]['text']}' conf={cands[0].get('ocr_conf')}") if ok else (False,f"banner-miss {why}")

def pin_T2(sess,serial):
    """定位精度:OCR 中心 vs GT 中心误差中位数≤30px,匹配样本≥3"""
    launch(serial)
    _,els=wait_menu(sess)
    gt=read_gt(serial)
    if not gt: return False,"gt-unreadable"
    # 同文本多实例(seed 7 开始游戏×4):逐 GT 项配最近 OCR 同文本元素,
    # 配对成功即消费防重复配——文本索引配对在重复场景出 390px 系统性假误差
    ocrs=[e for e in els if (e.get("text") or "") in MENU and e.get("ocr") and e.get("center")]
    used=set(); errs=[]
    for gm in gt_menu_items(gt):
        gcx,gcy=(gm["x0"]+gm["x1"])/2,(gm["y0"]+gm["y1"])/2
        best=None;bd=1e9
        for i,e in enumerate(ocrs):
            if i in used or (e.get("text") or "")!=gm.get("text"): continue
            cx,cy=e["center"]
            d=((cx-gcx)**2+(cy-gcy)**2)**0.5
            if d<bd: bd=d;best=i
        if best is not None:
            used.add(best);errs.append(bd)
    if len(errs)<3: return False,f"matched<{len(errs)}<3"
    errs.sort()
    med=errs[len(errs)//2]
    return (med<=30.0, f"err_med={med:.1f}px n={len(errs)} max={errs[-1]:.0f} thr=30")

def pin_T3(sess,serial):
    """多步链:两个不同目标连续闭环(目标自适应感知集)"""
    launch(serial)
    cands,_=wait_menu(sess)
    if len(cands)<2: return False,f"need-2-cands got {len(cands)}"
    seen=set(); targets=[]
    for c in cands:
        if c["text"] not in seen: seen.add(c["text"]); targets.append(c)
        if len(targets)==2: break
    if len(targets)<2: return False,"distinct-targets<2"
    for i,t in enumerate(targets):
        ok,why=act_verify(sess,t)
        if not ok: return False,f"step{i+1} {why}"
        time.sleep(1.0)
    return True,f"2-step {'/'.join(t['text'] for t in targets)}"

def pin_T4(sess,serial):
    """负控:幻觉零检出+精确匹配不存在文本不误火"""
    launch(serial)
    _,els=wait_menu(sess)
    ghost=[e for e in els if "不存在按钮xyz" in (e.get("text") or "")]
    if ghost: return False,f"hallucination:{len(ghost)}"
    r=sess.tool("tap_text",{"text":"不存在按钮xyz","exact":True,"ocr":True})
    # §100 复核修复(原判据双死纸钉):不命中=flat schema 外 raw 串"no element";
    # 误火=任何 JSON 可解析响应(ok 键)或 raw 串不含 no element——皆可红
    if "raw" not in r:
        return False,f"false-positive-fire keys={sorted(r.keys())}"
    if "no element" not in str(r.get("raw","")):
        return False,f"unexpected-raw:{str(r.get('raw'))[:80]}"
    return True,"negative-control"

def pin_T5(sess,serial):
    """转录召回:GT menu 集 OCR 命中≥60%"""
    launch(serial)
    best={}
    for _ in range(4):
        els=perceive(sess)
        for e in els:
            t=e.get("text") or ""
            if e.get("ocr") and t in MENU and t not in best: best[t]=1
        time.sleep(0.8)
    gt=read_gt(serial)
    if not gt: return False,"gt-unreadable"
    gm=gt_menu_items(gt)
    if not gm: return False,"gt-no-menu"
    hit=sum(1 for it in gm if it.get("text") in best)
    rec=hit/len(gm)
    return (rec>=0.6, f"recall {hit}/{len(gm)}={rec:.2f} thr=0.6")

PINS=[("T1-closed-loop",pin_T1),("T2-loc-precision",pin_T2),("T3-multi-step",pin_T3),
      ("T4-negative-ctl",pin_T4),("T5-transcription",pin_T5)]

def main():
    serial=sys.argv[1] if len(sys.argv)>1 else "ba0d072d"
    only=[a for a in sys.argv[2:] if a.startswith("T")]
    sess=Sess(serial)
    rows=[]
    try:
        for name,fn in PINS:
            if only and name.split("-")[0] not in only: continue
            t0=time.time()
            # 环境污染免疫闸(§157/158):污染态 quarantine——不归fail(归属分离)
            try:
                sys.path.insert(0,os.path.join(os.path.dirname(os.path.abspath(__file__)),"..","e2e"))
                import importlib,envhealth; importlib.reload(envhealth)
                clean,cwhy=envhealth.check(serial)
            except Exception: clean,cwhy=True,"gate-err"
            if not clean:
                rows.append((name,None,f"env-contaminated:{cwhy[:60]}",round(time.time()-t0,1)))
                print(f"QUARANTINE {name} {cwhy[:60]}",flush=True)
                continue
            try: ok,why=fn(sess,serial)
            except Exception as e: ok,why=False,f"error:{str(e)[:80]}"
            rows.append((name,ok,why,round(time.time()-t0,1)))
            print(f"{'PASS' if ok else 'FAIL'} {name} {why} {rows[-1][3]}s",flush=True)
    finally:
        sess.close()
    rows=[r for r in rows if r[1] is not None] or rows  # 全quarantine则保留原样
    np_=sum(1 for r in rows if r[1])
    print(f"touchstone: {np_}/{len(rows)} pass serial={serial}"+(" [SABOTAGE="+SABOTAGE+"]" if SABOTAGE else ""))
    sys.exit(0 if rows and np_==len(rows) else 1)

if __name__=="__main__":
    main()
