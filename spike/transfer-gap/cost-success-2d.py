#!/usr/bin/env python3
"""成本×成败二维表复现器(ms_921198ca-t7 修订版)
纳入规则(公布版 v1,2026-12-07):
- 批次源:rel自由批/rep路径约束批/fail注定批/anchorbatch-B臂 的全部 jsonl  transcript;
- 成败口径:收割log的 host_pass(host判定,非agent自报);无host记录run剔除;
- 成本口径:transcript末帧 totalTokens(累计量,非增量);
- 电池wp主批有意不并入混合均值:任务型不同(电池胞格成本锚132k/run vs 蓝牙37-50k),
  跨任务混合均值=任务构成伪影,只有批内对照有因果解读力(t4审计结论)。
已知局限:失败run成本升高部分混任务型效应(注定批全败by design),批内对照已分离主体;
批内样本n小(4-8),方向性证据非确证。
"""
import re,glob,json,sys
spec=[('/tmp/l2-rel*-bt-off-*.jsonl','rel自由'),('/tmp/l2-rep*-settings*.jsonl','rep约束'),
      ('/tmp/l2-fail*.jsonl','fail注定'),('/tmp/l2-B*correct*.jsonl','B臂')]
rows=[]
for pat,label in spec:
    logs={}
    for lg in glob.glob('/tmp/relbatch*.log')+glob.glob('/tmp/failbatch*.log')+glob.glob('/tmp/anchorbatch*.log'):
        for l in open(lg,errors='ignore'):
            if '"log"' in l and '"host_pass"' in l:
                try: d=json.loads(l); logs[d['log'].split('/')[-1]]=d['host_pass']
                except: pass
    for f in sorted(glob.glob(pat)):
        txt=open(f,errors='ignore').read()
        ms=re.findall(r'"totalTokens":\s*(\d+)',txt)
        hp=logs.get(f.split('/')[-1],'?')
        rows.append((label,f.split('/')[-1][:14],hp,int(ms[-1]) if ms else 0))
succ=[r[3] for r in rows if r[2]==True]; fail=[r[3] for r in rows if r[2]==False]
for r in rows: print('|'.join(map(str,r)))
print(f"\n成功avg={sum(succ)//len(succ)}(n={len(succ)}) 失败avg={sum(fail)//len(fail)}(n={len(fail)})" if succ and fail else "样本不足")
# 批内对照(因果内核)
for label in ['rel自由']:
    s=[r[3] for r in rows if r[0]==label and r[2]==True]; f=[r[3] for r in rows if r[0]==label and r[2]==False]
    if s and f: print(f"批内对照[{label}]:失败avg{sum(f)//len(f)} vs 成功avg{sum(s)//len(s)}")
