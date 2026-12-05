# 物证归档登记(ms t1,公开管线)

## 已归档入仓
- `spike/transfer-gap/machinecount.py`——机数v2.1计数器(测量基建,protocol引用物)
- `spike/virtual-display/VdKey.java`/`VdNav.java`——VD key径小米命中证法探针(§187-193证法物证)

## 豁免登记(/tmp ephemera,不入仓)
| 物证 | 豁免理由 |
|---|---|
| `/tmp/l2-*.jsonl`(148份transcript) | 单份最大1MB+总量~50MB,原始wire日志可再生(重跑即新transcript);**衍生结论已全部入ledger**,机数重mining脚本在仓可复算 |
| `/tmp/l2*.log`(批次硬状态) | 同上,hard-state摘要已入ledger |
| `/tmp/t2-*.py`/`l2n-expansion.sh`等一次性判决器 | 口径逻辑已建制化入machinecount.py,一次性脚本系过程物 |
| `/tmp/vd*.log/png` | VD spike证据链已入SPIKE-REPORT.md+ledger |
| `/tmp/l2sr-xm.log`等进行中批次 | 当波测量完结后转结论入ledger,同transcript豁免 |

纪律:豁免≠丢弃——/tmp存活期内可复核;重启灭失后结论以ledger为唯一权威来源。
