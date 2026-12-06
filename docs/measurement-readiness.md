# 三段论选址序(oracle-first,ms_f164ee35立法)

测量实验选址必须按序过三段,跳段=无效实验:

## ①先证可判(judge-valid)
- judge读径stock-readable优先;OEM自定义键须有映射标定证据;
- 手工制造正态+反态,judge双方向读回正确——只做空态标定=幽灵陷阱;
- judge-invalid悬案不得带入实验(电池白名单案:MIUI省电UI↔deviceidle映射未证即点火,pilot全批次污染封存)。

### ①.5 初态泄漏审计(可靠性测量第一前置)
- host_pass=true可被初态已满足伪造(NOP-LEAK假绿三例实锤);
- 每run点火前oracle读径先证反态,失败即abort+harness缺陷登记。

## ②再证难(np-difficult)
- np-only预筛2-3run;np全PASS地板效应=胞格死(xm wifi-on教训);
- np全FAIL须分辨「难」vs「不可能」vs「judge盲」——wp pilot一发裁决(电池案wp1机数21零态变→胞格死刑);
- 难度呈双峰断裂者(brightness案)不适做步数测量,可作成功率/墙钟测量。

## ③再测量(measure)
- 预注册先commit再点火(时序证据链);双臂配平ABBA;防peeking;
- 测量对象=墙钟/token主尺,步数仅旁证(步数尺已判死,仪器-臂交互污染实锤)。
