#!/usr/bin/env python3
"""W2a 对拍执行器:冻结语料同批跑全引擎全配置,产出 <stem>.ocr.json + 延迟
用法: shootout.py <corpus_dir> <out_root> [engine-filter]
"""
import json, os, sys, subprocess, time, glob, tempfile
from concurrent.futures import ProcessPoolExecutor

CORPUS = sys.argv[1] if len(sys.argv) > 1 else "spike/ocr-corpus"
OUTROOT = sys.argv[2] if len(sys.argv) > 2 else "spike/ocr-shootout"
FILT = sys.argv[3] if len(sys.argv) > 3 else ""
TESSDATA = os.path.join(os.path.dirname(os.path.abspath(__file__)), "tessdata")

def tess_run(args):
    png, psm, quality, upscale, outdir = args
    stem = os.path.basename(png).replace(".png", "")
    ofp = os.path.join(outdir, stem + ".ocr.json")
    if os.path.exists(ofp): return (stem, "cached")
    from PIL import Image
    im = Image.open(png)
    if upscale == 2:
        im = im.resize((im.width * 2, im.height * 2), Image.LANCZOS)
    with tempfile.NamedTemporaryFile(suffix=".png", delete=False) as t:
        im.save(t.name)
        tmp = t.name
    t0 = time.time()
    env = dict(os.environ, TESSDATA_PREFIX=os.path.join(TESSDATA, quality))
    r = subprocess.run(
        ["tesseract", tmp, "stdout", "-l", "chi_sim+eng", "--psm", str(psm), "tsv"],
        capture_output=True, text=True, env=env, timeout=120)
    lat = (time.time() - t0) * 1000
    os.unlink(tmp)
    # TSV 行级聚合:同 block/par/line 文本无空格拼接(CJK 字符逐字切分)
    lines = {}
    for row in r.stdout.splitlines()[1:]:
        c = row.split("\t")
        if len(c) < 12 or not c[11].strip(): continue
        try:
            conf = float(c[10])
            if conf < 0: continue
            key = (c[2], c[3], c[4], c[5])  # block,par,line,word? -> group by block/par/line
            key = (c[2], c[3], c[4])
            x, y, w, h = int(c[6]), int(c[7]), int(c[8]), int(c[9])
            if key not in lines:
                lines[key] = {"text": [], "x0": x, "y0": y, "x1": x + w, "y1": y + h}
            lines[key]["text"].append(c[11].strip())
            lines[key]["x0"] = min(lines[key]["x0"], x)
            lines[key]["y0"] = min(lines[key]["y0"], y)
            lines[key]["x1"] = max(lines[key]["x1"], x + w)
            lines[key]["y1"] = max(lines[key]["y1"], y + h)
        except (ValueError, IndexError):
            continue
    items = []
    for v in lines.values():
        txt = "".join(v["text"])
        if not txt: continue
        it = {"text": txt, "x0": v["x0"], "y0": v["y0"], "x1": v["x1"], "y1": v["y1"]}
        if upscale == 2:
            for k in ("x0", "y0", "x1", "y1"): it[k] //= 2
        items.append(it)
    json.dump({"items": items, "latency_ms": round(lat)}, open(ofp, "w"))
    return (stem, f"{len(items)} items {lat:.0f}ms")

def rapid_run(args):
    png, outdir = args
    stem = os.path.basename(png).replace(".png", "")
    ofp = os.path.join(outdir, stem + ".ocr.json")
    if os.path.exists(ofp): return (stem, "cached")
    from rapidocr_onnxruntime import RapidOCR
    engine = RapidOCR()
    t0 = time.time()
    result, _ = engine(png)
    lat = (time.time() - t0) * 1000
    items = []
    if result:
        for box, txt, conf in result:
            xs = [p[0] for p in box]; ys = [p[1] for p in box]
            items.append({"text": txt, "x0": int(min(xs)), "y0": int(min(ys)),
                          "x1": int(max(xs)), "y1": int(max(ys))})
    json.dump({"items": items, "latency_ms": round(lat)}, open(ofp, "w"))
    return (stem, f"{len(items)} items {lat:.0f}ms")

def main():
    pngs = sorted(glob.glob(os.path.join(CORPUS, "harness_*.png")))
    print(f"corpus: {len(pngs)} harness frames")
    # tesseract 配置扫描: psm{3,6,11} x fast/best x upscale{1,2}
    if not FILT or FILT == "tess":
        for quality in ("fast", "best"):
            for psm in (3, 6, 11):
                for upscale in (1, 2):
                    tag = f"tess_{quality}_psm{psm}_x{upscale}"
                    outdir = os.path.join(OUTROOT, tag)
                    os.makedirs(outdir, exist_ok=True)
                    jobs = [(p, psm, quality, upscale, outdir) for p in pngs]
                    with ProcessPoolExecutor(8) as ex:
                        for stem, msg in ex.map(tess_run, jobs):
                            pass
                    print(f"{tag}: done")
    if not FILT or FILT == "rapid":
        outdir = os.path.join(OUTROOT, "rapidocr")
        os.makedirs(outdir, exist_ok=True)
        # rapidocr 引擎加载贵,串行但引擎复用——改写为单进程批跑
        from rapidocr_onnxruntime import RapidOCR
        engine = RapidOCR()
        for p in pngs:
            stem = os.path.basename(p).replace(".png", "")
            ofp = os.path.join(outdir, stem + ".ocr.json")
            if os.path.exists(ofp): continue
            t0 = time.time()
            result, _ = engine(p)
            lat = (time.time() - t0) * 1000
            items = []
            if result:
                for box, txt, conf in result:
                    xs = [q[0] for q in box]; ys = [q[1] for q in box]
                    items.append({"text": txt, "x0": int(min(xs)), "y0": int(min(ys)),
                                  "x1": int(max(xs)), "y1": int(max(ys))})
            json.dump({"items": items, "latency_ms": round(lat)}, open(ofp, "w"))
        print("rapidocr: done")

if __name__ == "__main__":
    main()
