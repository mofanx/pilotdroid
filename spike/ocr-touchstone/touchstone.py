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

def launch(serial,seed=7):
    sh(serial,"am","force-stop",PKG)
    if SABOTAGE=="no-launch": return
    for _ in range(2):
        sh(serial,"am","start","-n",PKG+"/.HarnessActivity","--ei","seed",str(seed))
        time.sleep(0.8)
        if sh(serial,"pidof",PKG): break
    time.sleep(1.5)

def perceive(sess):
    return sess.tool("describe_screen",{"ocr":True}).get("elements",[])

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

def act_verify(sess,e,expect=None):
    """tap 元素中心→轮询 hit:<text> 横幅。expect 可覆盖(破坏性)。"""
    cx,cy=e["center"]
    sess.tool("tap",{"x":cx,"y":cy})
    want="hit:"+(expect if expect is not None else e["text"])
    if SABOTAGE=="wrong-text": want="hit:不存在xyz"
    deadline=time.time()+6
    last=[]
    while time.time()<deadline:
        last=[(x.get("text") or "") for x in perceive(sess) if x.get("ocr")]
        for t in last:
            if want in t: return True,t
        time.sleep(0.9)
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
            try: ok,why=fn(sess,serial)
            except Exception as e: ok,why=False,f"error:{str(e)[:80]}"
            rows.append((name,ok,why,round(time.time()-t0,1)))
            print(f"{'PASS' if ok else 'FAIL'} {name} {why} {rows[-1][3]}s",flush=True)
    finally:
        sess.close()
    np_=sum(1 for r in rows if r[1])
    print(f"touchstone: {np_}/{len(rows)} pass serial={serial}"+(" [SABOTAGE="+SABOTAGE+"]" if SABOTAGE else ""))
    sys.exit(0 if rows and np_==len(rows) else 1)

if __name__=="__main__":
    main()
