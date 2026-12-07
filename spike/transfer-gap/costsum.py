#!/usr/bin/env python3
# costsum——usage帧成本提取器(ms_921198ca):jsonl→usage_update峰值
import json,sys,glob
def run_cost(f):
    try:
        mx=0
        for l in open(f):
            if not l.strip(): continue
            try: r=json.loads(l)
            except: continue
            u=((r.get('msg',{}) or {}).get('params',{}) or {}).get('update',{})
            if isinstance(u,dict) and u.get('sessionUpdate')=='usage_update':
                mx=max(mx,u.get('used',0))
        return mx
    except FileNotFoundError: return 0
if __name__=='__main__':
    total=0
    for pat in sys.argv[1:]:
        for f in sorted(glob.glob(pat)):
            c=run_cost(f); total+=c
            print(f.split('/')[-1][:44],c)
    print("TOTAL",total)
