"""pilotdroid OCR sidecar——rapidocr 常驻进程,stdio JSON-lines 协议
serve 按需 spawn,一次引擎加载摊销到会话级。
协议:每行一个JSON请求 {"png": path, "mode": "fast"|"quality"}
     应答一行 {"items":[{text,x0,y0,x1,y1}], "latency_ms", "mode"} 或 {"error":...}
预处理契约:0.5x LANCZOS 缩放(W2a 实证质量零损失),bounds 已乘2回原分辨率。
fast=det480+nocls(268ms级) quality=默认det(1s级) —— W2a §69 双操作点。
"""
import sys, json, time

def main():
    try:
        from rapidocr import RapidOCR
    except ImportError:
        print(json.dumps({"error": "rapidocr not installed — pip install 'pilotdroid[ocr]'"}), flush=True)
        sys.exit(3)
    from PIL import Image
    engines = {}
    def get(mode):
        if mode not in engines:
            if mode == "fast":
                engines[mode] = RapidOCR(params={"Det.limit_side_len": 480, "Det.limit_type": "max", "Global.use_cls": False})
            else:
                engines[mode] = RapidOCR()
        return engines[mode]
    # 就绪信号
    print(json.dumps({"ready": True}), flush=True)
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            req = json.loads(line)
            mode = req.get("mode", "fast")
            if mode not in ("fast", "quality"):
                mode = "fast"
            im = Image.open(req["png"])
            sc = 0.5
            im2 = im.resize((int(im.width * sc), int(im.height * sc)), Image.LANCZOS)
            inv = 1.0 / sc
            t0 = time.time()
            r = get(mode)(im2)
            lat = (time.time() - t0) * 1000
            items = []
            if r.txts is not None and len(r.txts):
                for box, txt, cf in zip(r.boxes, r.txts, r.scores):
                    xs = [q[0] for q in box]; ys = [q[1] for q in box]
                    items.append({"text": txt, "conf": round(float(cf), 3),
                                  "x0": round(min(xs) * inv), "y0": round(min(ys) * inv),
                                  "x1": round(max(xs) * inv), "y1": round(max(ys) * inv)})
            print(json.dumps({"items": items, "latency_ms": round(lat), "mode": mode}), flush=True)
        except Exception as e:
            print(json.dumps({"error": str(e)[:200]}), flush=True)

if __name__ == "__main__":
    main()
