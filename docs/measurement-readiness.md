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

## passive收割protocol(2026-12-07,ms_12713f93)
**收割执行清单(12-08 08:01现象钟成熟后首个在场者机械执行)**:
1. 重授权核查消歧:全程grep v1+v2日志grant字段——若出现空/缺失后再恢复=MIUI曾收权(收权实锤),
  若48h全程连续在岗=未收权(生存证据),**重启confound以此消歧不以来watcher uptime**;
2. state-restored核对:各批次末态复原记录复核(bt_on=1/radio=ON)防实验残渣污染passive结论;
3. 终局判决二分支写入报告:收权(时刻+前后样本)/未收权(48h生存下界)——
  伴生模式产品化生死参数落地;
4. 72h延伸点若在轨一并收割,注明延伸窗。

## hw磁贴语义基线protocol(2026-12-07,防第三次语义未标定就解读)
跨OEM zombie普查铁律:**人基线语义标定必须先于任何zombie判定**——
EMUI磁贴短按/长按语义未查明前(tap=开关?进设置?长按相反?),禁止解读任何注入tap结果;
「UI语义差异」与「zombie有无」未分离的观测一律不计入普查数据。
标定工序:hw控制中心展开→短按磁贴截图取证行为类(开关翻转/页面跳转)→必要时长按对照→语义写死入档后方可zombie探针。
