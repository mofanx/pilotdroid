#!/usr/bin/env python3
"""W2b 回归钉:rapidocr sidecar fast/quality 双态对冻结语料(24帧 harness GT)
自动评分——menu 召回/落点误差钉死阈值,引擎升级/预处理改动若退化即红。
用法: regression-pin.py [--corpus DIR]   exit 0=pass 1=pin 跌破
钉线依据: W2a §69 对拍实测基线向下浮动 5pp(引擎版本漂移容忍)
"""
import json, sys, glob, os, subprocess, time

CORPUS = os.path.join(os.path.dirname(__file__), "..", "ocr-corpus")
# 钉线:fast menu 召回 ≥0.70(W2a 实测 76.4%), 落点误差中位 ≤45px, 延迟 p50 ≤600ms
PINS = {"fast":     {"menu_recall": 0.70, "err_med": 45.0, "lat_p50": 600},
        "quality":  {"menu_recall": 0.78, "err_med": 45.0, "lat_p50": 1400}}

def iou(a, b):
    x0, y0 = max(a['x0'], b['x0']), max(a['y0'], b['y0'])
    x1, y1 = min(a['x1'], b['x1']), min(a['y1'], b['y1'])
    if x1 <= x0 or y1 <= y0: return 0.0
    inter = (x1-x0)*(y1-y0)
    aa = (a['x1']-a['x0'])*(a['y1']-a['y0']); bb = (b['x1']-b['x0'])*(b['y1']-b['y0'])
    return inter/(aa+bb-inter) if aa+bb-inter > 0 else 0

def norm(t): return ''.join(t.split())

def main():
    corpus = CORPUS
    for i, a in enumerate(sys.argv):
        if a == "--corpus" and i+1 < len(sys.argv): corpus = sys.argv[i+1]
    frames = sorted(glob.glob(os.path.join(corpus, "harness_*.png")))
    if not frames:
        print("FATAL: no harness frames in", corpus); return 2
    proc = subprocess.Popen(["python3", "-m", "pilotdroid.ocrsidecar"],
                            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    proc.stdout.readline()  # ready
    overall_fail = False
    for mode, pins in PINS.items():
        menu_hit = menu_total = 0
        errs, lats = [], []
        for fp in frames:
            gt_p = fp.replace(".png", ".gt.json")
            if not os.path.exists(gt_p): continue
            gt = json.load(open(gt_p))
            proc.stdin.write(json.dumps({"png": os.path.abspath(fp), "mode": mode})+"\n")
            proc.stdin.flush()
            res = json.loads(proc.stdout.readline())
            items = res.get("items", [])
            lats.append(res.get("latency_ms", 0))
            used = set()
            for g in gt["items"]:
                if g["role"] != "menu": continue
                menu_total += 1
                best, bestiou = None, 0
                for i, o in enumerate(items):
                    if i in used or norm(o.get("text","")) != norm(g["text"]): continue
                    v = iou(g, o)
                    if v > bestiou: best, bestiou = (i, o), v
                if best and bestiou >= 0.3:
                    used.add(best[0])
                    menu_hit += 1
                    gx, gy = (g['x0']+g['x1'])/2, (g['y0']+g['y1'])/2
                    ox, oy = (best[1]['x0']+best[1]['x1'])/2, (best[1]['y0']+best[1]['y1'])/2
                    errs.append(((gx-ox)**2+(gy-oy)**2)**0.5)
        recall = menu_hit/menu_total if menu_total else 0
        errs.sort(); lats.sort()
        err_med = errs[len(errs)//2] if errs else 999
        lat_p50 = lats[len(lats)//2] if lats else 9999
        ok = recall >= pins["menu_recall"] and err_med <= pins["err_med"] and lat_p50 <= pins["lat_p50"]
        overall_fail |= not ok
        print(f"[{mode}] menu_recall={recall:.3f}(pin≥{pins['menu_recall']}) "
              f"err_med={err_med:.1f}px(pin≤{pins['err_med']}) lat_p50={lat_p50}ms(pin≤{pins['lat_p50']}) "
              f"{'PASS' if ok else 'FAIL pin 跌破'}")
    proc.kill()
    print("regression-pin:", "PASS" if not overall_fail else "FAIL")
    return 1 if overall_fail else 0

if __name__ == "__main__":
    sys.exit(main())
