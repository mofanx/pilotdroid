#!/usr/bin/env python3
"""机数ground-truth计数器 v2.1——黑名单反转(t5/p3修法+t6实证驱动)
v2白名单枚举法结构性脆弱实锤:scroll/tap_text漏计致xm分离伪影(p0.029→0.103蒸发)。
v2.1原则:感知+宿主黑名单显式列名,未知工具**响亮报错**拒绝静默归类——
harness添新工具即迫使口径版本升级,不再静跌回感知类。"""
import json, sys
PERCEP={"describe_screen","screenshot","screenshot_annotated","query","dump","exists",
        "list_elements","select_device","list_devices","app_current"}
HOST_PREFIX=("List","Read","Ran","Search")  # 宿主侧工具(title动词态)
def count(path, strict=False):
    action=0; percep=0; host=0; unknown=[]; seen=set(); tools=[]
    try:
        for ln in open(path):
            if '"tool_call"' not in ln: continue
            try: d=json.loads(ln)
            except: continue
            u=d.get("msg",{}).get("params",{}).get("update",{})
            if u.get("sessionUpdate")!="tool_call": continue
            tid=u.get("toolCallId") or u.get("id")
            if tid and tid in seen: continue
            if tid: seen.add(tid)
            t=(u.get("title","") or "").replace("Calling ","").replace(" from pilotdroid","")
            tw=t.split(" ")[0].split(",")[0]
            if "verify_after" in t:
                inp=u.get("input") or u.get("rawInput") or {}
                if isinstance(inp,str):
                    try: inp=json.loads(inp)
                    except: inp={}
                inner=(inp.get("action") or {}).get("tool") if isinstance(inp,dict) else None
                if inner and inner not in PERCEP:
                    action+=1; tools.append(f"verify_after[{inner}]")  # 嵌套默认actuating(反转)
                else: percep+=1
                continue
            if tw in PERCEP: percep+=1; continue
            if t.startswith(HOST_PREFIX) or tw in HOST_PREFIX: host+=1; continue
            if tw in ("tap","tap_index","tap_text","swipe","scroll","press","keyevent","input_text",
                      "drag","back","app_start","set_text_index","long_press","long_press_drag"):
                action+=1; tools.append(tw); continue
            unknown.append(tw)  # 未知:响亮登记不静默
    except FileNotFoundError: return None
    return {"action":action,"percep":percep,"host":host,"unknown":unknown,"tools":tools}

if __name__=="__main__":
    for p in sys.argv[1:]:
        r=count(p)
        if r is None: print(p[-50:],"MISSING"); continue
        flag=f" !!UNKNOWN={set(r['unknown'])}" if r['unknown'] else ""
        print(p.split("/")[-1][:48], f"action={r['action']} percep={r['percep']} host={r['host']}{flag}")
