#!/usr/bin/env python3
"""OCR 对拍自动评分:召回率/精度/落点误差——零人肉标注
用法: score.py <corpus_dir> <ocr_result_dir> [--per-frame]
OCR 结果文件约定: <frame_stem>.ocr.json = {"items":[{"text":..., "x0","y0","x1","y1"}], "latency_ms":...}
匹配规则: 文本去空白严格相等 + IoU>=0.3 锚定(防同文本多实例串配)
"""
import json, sys, glob, os

def load(p):
    with open(p) as f: return json.load(f)

def iou(a, b):
    x0, y0 = max(a['x0'], b['x0']), max(a['y0'], b['y0'])
    x1, y1 = min(a['x1'], b['x1']), min(a['y1'], b['y1'])
    if x1 <= x0 or y1 <= y0: return 0.0
    inter = (x1-x0)*(y1-y0)
    aa = (a['x1']-a['x0'])*(a['y1']-a['y0'])
    bb = (b['x1']-b['x0'])*(b['y1']-b['y0'])
    return inter/(aa+bb-inter) if aa+bb-inter > 0 else 0

def center(b): return ((b['x0']+b['x1'])/2, (b['y0']+b['y1'])/2)

def norm(t): return ''.join(t.split())

def score_frame(gt, ocr):
    gt_items, ocr_items = gt['items'], ocr.get('items', [])
    used = set()
    matches = []
    for g in gt_items:
        best, bestiou = None, 0
        for i, o in enumerate(ocr_items):
            if i in used or norm(o.get('text','')) != norm(g['text']): continue
            v = iou(g, o)
            if v > bestiou: best, bestiou = (i, o), v
        if best and bestiou >= 0.3:
            used.add(best[0])
            gc, oc = center(g), center(best[1])
            err = ((gc[0]-oc[0])**2 + (gc[1]-oc[1])**2) ** 0.5
            matches.append({'text': g['text'], 'role': g['role'], 'err': err})
    menu_total = sum(1 for g in gt_items if g['role'] == 'menu')
    menu_hit = sum(1 for m in matches if m['role'] == 'menu')
    return {
        'gt_total': len(gt_items), 'hit': len(matches),
        'recall': len(matches)/len(gt_items) if gt_items else 0,
        'menu_recall': menu_hit/menu_total if menu_total else 0,
        'menu_hit': menu_hit, 'menu_total': menu_total,
        'precision': len(matches)/len(ocr_items) if ocr_items else 0,
        'ocr_count': len(ocr_items),
        'pos_err': sorted(m['err'] for m in matches),
        'latency_ms': ocr.get('latency_ms'),
    }

def main():
    corpus, ocrdir = sys.argv[1], sys.argv[2]
    per = '--per-frame' in sys.argv
    rows = []
    for gfp in sorted(glob.glob(os.path.join(corpus, '*.gt.json'))):
        stem = os.path.basename(gfp).replace('.gt.json', '')
        ofp = os.path.join(ocrdir, stem + '.ocr.json')
        if not os.path.exists(ofp): continue
        r = score_frame(load(gfp), load(ofp))
        r['frame'] = stem
        rows.append(r)
        if per:
            pe = r['pos_err']
            med = pe[len(pe)//2] if pe else -1
            print(f"{stem}: recall={r['recall']:.2f} menu={r['menu_hit']}/{r['menu_total']} "
                  f"prec={r['precision']:.2f} poserr_med={med:.0f}px lat={r['latency_ms']}")
    if not rows:
        print("no matched frame pairs"); sys.exit(1)
    agg = {
        'frames': len(rows),
        'recall': sum(r['recall'] for r in rows)/len(rows),
        'menu_recall': sum(r['menu_hit'] for r in rows)/max(1, sum(r['menu_total'] for r in rows)),
        'precision': sum(r['precision'] for r in rows)/len(rows),
    }
    allerr = sorted(e for r in rows for e in r['pos_err'])
    if allerr:
        agg['pos_err_median'] = allerr[len(allerr)//2]
        agg['pos_err_p90'] = allerr[int(len(allerr)*0.9)]
    lats = [r['latency_ms'] for r in rows if r['latency_ms']]
    if lats: agg['latency_med'] = sorted(lats)[len(lats)//2]
    print(json.dumps(agg, ensure_ascii=False))

if __name__ == '__main__': main()
