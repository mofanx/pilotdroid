# spike/doctor — 后台自动化产品化首夜 v0

测量主线oracle返投产品线的第一批产物。**看门狗spike-only范围**。

## doctor.py — 环境五体检
```
python3 doctor.py <serial> [--pkg com.gprobe] [--echo]
```
五检查:授权态/进程活/白名单(信息项)/蓝牙half-on(启发式)/注入回声(写态,默认跳过)。
输出结构化JSON,exit0=关键项全过。
**已知边界**:锁屏即死(主屏径,VD是关屏唯一载体§275)/xm-only实证(hw梯队标定中)
/halfon为启发式非判决——扫描空亦可因无设备在附近,且watcher与doctor读径不一致未裁决
(watcher报halfon=true时dumpsys state=ON,判读矩阵待立)。

## product_loop.py — sense→act→oracle-verify→report 产品循环
```
python3 product_loop.py <serial> <spec.json> [--report out.json]
```
l2runner核验内核(_readback_verify/judge)的产品化抽取。任务spec驱动,
act类型shell/tap/wait,oracle=host物理回读正则。**FAIL是一等公民**:
oracle失配即停(不续跑污染后续语义),全证据链入报告。

## 首夜实证(2026-12-07,§276)
- doctor xm只读PASS:五维与ground truth逐位一致(oracle全标定窗口);
- loop hw真实链SUCCESS:蓝牙设置页到达+物理态未污染双oracle;
- **loop首战即立功**:首发FAIL根因=oracle读径未标定(topResumedActivity为AOSP方言,
  EMUI用mResumedActivity)——测量闸1「judge标定」在产品侧的第一次实战验证;
- FAIL路径正负双向实证:注定失配spec正确报FAIL附证据。
