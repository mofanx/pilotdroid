#!/usr/bin/env python3
"""xpath fixture 对拍 harness(t3 lane, 2026-12-15)

同一冻结 XML fixture 上对比两条管线的求值结果:
  PD  — pilotdroid 用户级管线 compat/u2shim._xp_eval(含 shorthand 展开)
  U2  — uiautomator2 参照语义精确复刻: invisible-char  strip + tag=class 重写
        + strict_xpath 规范化 + lxml 全量 XPath1.0 求值

判读类目:
  MATCH      两侧命中集合一致(含共同空集)
  DIFF       两侧都出结果但集合不同(差异再注 subset/disjoint)
  PD-NIE     pilotdroid 诚实 NotImplementedError(设计内子集外)
  PD-ERR     pilotdroid 其他异常(实现 bug 信号)
  U2-ERR     u2 参照侧无法求值(lxml/strict 拒绝)
节点同一性键: 自根起的 child-index 路径(两树同源同构,路径可互认)。
"""
import re
import sys
import xml.etree.ElementTree as ET

sys.path.insert(0, "compat")
sys.path.insert(0, "/home/yan/.openclaw/workspace-devin/pilotdroid/compat")

import uiautomator2.exceptions as _u2ex  # noqa: E402  必须在u2shim前导入(环初始化顺序敏感)
from uiautomator2.xpath import strict_xpath  # noqa: E402
from lxml import etree  # noqa: E402

from u2shim import _xp_eval  # noqa: E402  (pilotdroid 用户级管线本尊)

FIXDIR = "/home/yan/.openclaw/workspace-devin/pilotdroid/spike/doctor/xpath-fixtures"
FIXTURES = ["f1-launcher.xml", "f2-settings-main.xml",
            "f3-settings-apps.xml", "f4-wifi.xml", "f5-invisible-char.xml"]

# (id, query, 设计意图注记)
QUERIES = [
    # A. shorthand 五态
    ("A1", "Network & internet", "bare text 简写"),
    ("A2", "%internet%", "SQL-LIKE contains"),
    ("A3", "Network%", "SQL-LIKE starts-with"),
    ("A4", "%internet", "SQL-LIKE ends-with"),
    ("A5", "@com.android.settings:id/settings_homepage_container", "@rid 简写"),
    ("A6", "com.android.settings:id/settings_homepage_container", "裸 pkg:id"),
    ("A7", "Profile picture", "bare text命中desc-only节点(u2三attr or)"),
    ("A8", "%Profile%", "SQL-LIKE命中desc-only节点"),
    # B. class-as-tag(u2 用户最常见形态)
    ("B1", "//android.widget.TextView", "class-as-tag 全扫"),
    ("B2", "//android.widget.TextView[@text='Network & internet']", "class-as-tag+谓词"),
    ("B3", "//android.widget.FrameLayout//android.widget.TextView", "class-as-tag 层级"),
    ("B4", "//*[@content-desc]", "desc存在性对照(两管线应一致)"),
    ("B5", "//android.widget.ImageView", "非TextView class-as-tag"),
    # C. node-tag 倒置语义
    ("C1", "//node", "裸 node tag"),
    ("C2", "//node[@class='android.widget.TextView']", "node+class谓词(pilotdroid方言)"),
    # D. 层级/步
    ("D1", "/hierarchy/node", "绝对路径单步"),
    ("D2", "//*[@text='Settings']/..", "parent 步"),
    ("D3", "//node/node", "child 两步"),
    # E. 谓词族
    ("E1", "//*[@clickable='true']", "attr等值"),
    ("E2", "//*[@resource-id]", "attr存在性"),
    ("E3", "//*[@clickable='true' and @enabled='true']", "and组合"),
    ("E4", "//*[contains(@text,'net') or contains(@content-desc,'net')]", "or组合双attr"),
    ("E5", "//*[contains(@text,'Network')]", "contains()"),
    ("E6", "//*[starts-with(@text,'Net')]", "starts-with()"),
    ("E7", "//*[not(@text='')]", "not()谓词"),
    ("E8", "//*[@text!='']", "不等谓词"),
    ("E9", "//*[ends-with(@text,'internet')]", "ends-with()(xpath2.0!)"),
    ("E10", "//*[@text='Network & internet']", "精确text(f5隐形字符分叉case)"),
    # F. 索引/位置
    ("F1", "//node[1]", "per-parent位置谓词"),
    ("F2", "//*[@clickable='true'][1]", "过滤后位置"),
    # G. axes
    ("G1", "//*[@text='Settings']/parent::*", "parent axis显式"),
    ("G2", "//*[@text='Network & internet']/ancestor::*", "ancestor axis"),
    ("G3", "//node[1]/following-sibling::*", "following-sibling"),
    ("G4", "//node[last()]/preceding-sibling::*", "preceding-sibling+last()(NIE预期)"),
    # H. union
    ("H1", "//node[@text='Settings'] | //node[@text='Wi-Fi']", "union两路"),
    # I. NIE 预期(设计内子集外)
    ("I1", "//node[last()]", "last()函数"),
    ("I2", "//node/@text", "attribute轴"),
    ("I3", "//node/following::node", "following非sibling"),
]


def pd_eval(xml: str, q: str):
    """pilotdroid 用户级管线. -> ('ok', keys) | ('nie', msg) | ('err', msg)"""
    try:
        root = ET.fromstring(xml)
    except Exception as e:
        return ("err", f"fixture-parse:{e}")
    try:
        hits = _xp_eval(root, q)
    except NotImplementedError as e:
        return ("nie", str(e)[:90])
    except Exception as e:
        return ("err", f"{type(e).__name__}:{str(e)[:80]}")
    return ("ok", [et_key(e, root) for e in hits])


def et_key(el, root):
    """xml.etree 元素的根起 index-path 键."""
    pmap = {c: p for p in root.iter() for c in p}
    path = []
    cur = el
    while cur in pmap:
        p = pmap[cur]
        path.append(list(p).index(cur))
        cur = p
    return tuple(reversed(path))


def u2_eval(xml: str, q: str):
    """u2 参照语义精确复刻. -> ('ok', keys) | ('err', msg)"""
    try:
        xq = strict_xpath(q)
    except Exception as e:
        return ("err", f"strict:{type(e).__name__}:{str(e)[:60]}")
    clean = re.sub(r'[\u200B-\u200F\uFEFF]', '', xml)
    try:
        root = etree.fromstring(clean.encode("utf-8"))
        for node in root.xpath("//node"):
            cls = node.attrib.pop("class", "")
            node.tag = re.sub(r"[^A-Za-z0-9_.-]", "", cls) or "node"
        matches = root.xpath(xq, namespaces={
            "re": "http://exslt.org/regular-expressions"})
    except Exception as e:
        return ("err", f"{type(e).__name__}:{str(e)[:70]}")
    keys = []
    for m in matches:
        if not isinstance(m, etree._Element):
            keys.append(("non-element", str(m)[:30]))
            continue
        path = []
        cur = m
        while cur.getparent() is not None:
            p = cur.getparent()
            path.append(p.index(cur))
            cur = p
        keys.append(tuple(reversed(path)))
    return ("ok", keys)


def main():
    rows = []
    for fx in FIXTURES:
        xml = open(f"{FIXDIR}/{fx}", encoding="utf-8").read()
        for qid, q, note in QUERIES:
            ps, pv = pd_eval(xml, q)
            us, uv = u2_eval(xml, q)
            if ps == "nie":
                cat = "PD-NIE"
            elif ps == "err":
                cat = "PD-ERR"
            elif us == "err":
                cat = "U2-ERR" if ps == "ok" else "PD-ok?U2-err"
                if ps == "ok":
                    cat = "DIFF-U2ERR"  # pd能求值而u2不能(语义面反超)
            elif set(pv) == set(uv):
                cat = "MATCH"
            else:
                cat = "DIFF"
            extra = ""
            if cat == "DIFF":
                pset, uset = set(pv), set(uv)
                only_p, only_u = pset - uset, uset - pset
                rel = "subset-pd⊂u2" if not only_p else \
                      "superset-pd⊃u2" if not only_u else "disjoint"
                extra = f"{rel} pd={len(pset)} u2={len(uset)} onlyPD={len(only_p)} onlyU2={len(only_u)}"
            elif cat == "MATCH":
                extra = f"hits={len(pv)}"
            elif cat == "PD-NIE":
                extra = pv if isinstance(pv, str) else ""
            elif cat == "DIFF-U2ERR":
                extra = f"pd_hits={len(pv)} u2:{uv}"
            rows.append((fx, qid, q, cat, extra, note))
            print(f"{fx}|{qid}|{cat}|{extra}|{q[:60]}")

    print("\n===SUMMARY===")
    from collections import Counter
    c = Counter(r[3] for r in rows)
    for k, v in sorted(c.items()):
        print(f"{k}: {v}")
    total = len(rows)
    print(f"total: {total}")
    # DIFF 明细单独再打印便于归因
    print("\n===DIFF明细===")
    for r in rows:
        if r[3] == "DIFF":
            print(f"{r[0]}|{r[1]}|{r[4]}|{r[2][:70]}")


if __name__ == "__main__":
    main()
