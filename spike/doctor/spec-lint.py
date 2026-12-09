#!/usr/bin/env python3
"""spec-lint:夜安分级机械闸(night-safety-grading.md执行器)
用法: spec-lint.py <spec.json> — exit 1=拒收,违反=立法空转防线"""
import json, sys
def lint(path):
    spec = json.load(open(path))
    errs = []
    for item in spec.get('batch', []):
        tid = item.get('id', '?')
        tier = item.get('night_tier')
        if tier not in ('L1', 'L2', 'L3'):
            errs.append(f"{tid}: night_tier缺失或非法({tier!r})—— grading.md强制字段,缺=拒收")
        if tier == 'L1':
            errs.append(f"{tid}: L1涉声禁夜——夜间批次绝对禁止,无豁免通道")
    if not spec.get('batch'):
        errs.append("batch为空")
    return errs
if __name__ == '__main__':
    errs = lint(sys.argv[1])
    for e in errs: print(f"REJECT: {e}")
    if errs: sys.exit(1)
    print(f"PASS: {sys.argv[1]} 夜安分级机械闸过")
