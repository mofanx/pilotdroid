#!/bin/bash
# 真值表lint(ms_921198ca):prereg判决映射分支枚举穷尽性检查
# 用法:truthtable-lint.sh <prereg文件> <分支变量数n>——判决映射行数<2^n警告(人工review闸,不硬拒commit)
f="$1"; n="${2:-2}"
need=$((2**n))
rows=$(grep -cE '^\s*[-|].*(分支|情形|case|若|若则)' "$f" 2>/dev/null)
echo "TRUTHLINT:$f 分支行数=$rows 穷尽需求≥$need(n=$n)"
[ "$rows" -lt "$need" ] && echo "TRUTHLINT-WARN:映射或未尽穷,review需人工核" && exit 1
echo "TRUTHLINT-PASS"; exit 0
