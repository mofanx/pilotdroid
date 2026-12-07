#!/bin/bash
# 真值表lint(ms_921198ca):prereg判决映射分支枚举穷尽性检查
# 用法:truthtable-lint.sh <prereg文件> <分支变量数n>——判决映射行数<2^n警告(人工review闸,不硬拒commit)
# 能力边界(t7修订,诚实降级):本器是行数启发式——【只能探缺,不能证完备】。
# PASS仅意味行数达标,不证明映射语义穷尽;分支行靠关键词正则匹配,措辞变体即漏。
# 阴性路径留痕:v1对failtask prereg WARN(探缺有效实证),但无任何PASS可证明完备性的证据——
# 穷尽性终审权始终在人工review,本器只是防呆网。
f="$1"; n="${2:-2}"
need=$((2**n))
rows=$(grep -cE '^\s*[-|].*(分支|情形|case|若|若则)' "$f" 2>/dev/null)
echo "TRUTHLINT:$f 分支行数=$rows 穷尽需求≥$need(n=$n)"
[ "$rows" -lt "$need" ] && echo "TRUTHLINT-WARN:映射或未尽穷,review需人工核" && exit 1
echo "TRUTHLINT-PASS"; exit 0
