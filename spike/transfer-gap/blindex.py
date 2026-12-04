#!/usr/bin/env python3
"""成分分离尺盲评混淆器(§159)——transcript臂标签剥离+随机映射。
用法:
  python3 blindex.py mask   # 扫描/tmp/l2-*.jsonl生成盲态副本+mapping
  python3 blindex.py unmask # 揭盲(打印mapping)
盲评纪律:归因者只看 blind-X.jsonl,归因记录入档后方可 unmask 对照。"""
import json, os, sys, glob, random, hashlib, re

MAPFILE = "/tmp/l2-blindmap.json"
BLINDDIR = "/tmp/l2-blind"

def mask():
    os.makedirs(BLINDDIR, exist_ok=True)
    files = sorted(glob.glob("/tmp/l2-*.jsonl"))
    mapping = {}
    random.seed()  # 非固定种子=真盲
    idx = 0
    random.shuffle(files)  # 真盲:乱序分配id防排序泄漏臂聚类
    for f in files:
        if BLINDDIR in f: continue
        base = os.path.basename(f)
        # 臂标签在文件名中:...-no-prior-... / ...-with-prior-...
        arm = "with-prior" if "with-prior" in base else ("no-prior" if "no-prior" in base else None)
        if arm is None: continue
        idx += 1
        bid = "blind-%02d" % idx
        # 副本内容逐行剥离arm字段(日志行内含"arm"字段的jsonl)
        out = os.path.join(BLINDDIR, bid + ".jsonl")
        with open(f) as fi, open(out, "w") as fo:
            for line in fi:
                try:
                    obj = json.loads(line)
                    obj.pop("arm", None)
                    def _strip(o):
                        if isinstance(o, dict): return {k: _strip(v) for k, v in o.items()}
                        if isinstance(o, list): return [_strip(x) for x in o]
                        if isinstance(o, str) and len(o) > 300 and ("参考知识" in o or "pilotdroid" in o.lower() or "describe_screen" in o):
                            return "[PROMPT-REDACTED]"
                        return o
                    obj = _strip(obj)
                    # 内容级剥先验(§161):prompt内嵌「参考知识」段regex剥除
                    raw = json.dumps(obj, ensure_ascii=False)
                    raw = re.sub(r"(\"prompt\":\s*\")[^\"]{200,}?(\")", r"\1[PROMPT-REDACTED]\2", raw)
                    fo.write(raw + "\n")
                except Exception:
                    fo.write(line)
                # 内容级剥先验(§161 t3复核):ia_prior「参考知识」段逐字嵌prompt随transcript全录——臂身份正文泄漏
                # 对json行亦须字符串级剥除:session/prompt出站行整体替换先验段
        mapping[bid] = {"src": base, "arm": arm}
    json.dump(mapping, open(MAPFILE, "w"), indent=1, ensure_ascii=False)
    print(f"盲态副本 {len(mapping)} 份 → {BLINDDIR}/;mapping → {MAPFILE}")
    print("归因纪律:先盲评填表,再 unmask 对照")

def unmask():
    m = json.load(open(MAPFILE))
    for bid, info in sorted(m.items()):
        print(f"{bid} = {info['arm']:>10s}  ({info['src']})")

if __name__ == "__main__":
    {"mask": mask, "unmask": unmask}[sys.argv[1]]()
