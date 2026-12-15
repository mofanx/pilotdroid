# d1xm 白昼压缩簇首簇报告(§358,2026-12-15 下午窗)

## 判词:mini-batch建制首战全绿——6/6轮PASS+注入2/2双命中+跨stratum分布一致性首证据阳性

### 建制参数(立法先行,docs/night-ops.md第七节)
- stratum=day-compressed永分立记账,价值=keeper工况包络标定非充夜样本数;
- confound三轴在案:doze态/热状态/基线负载不同构,不并入夜间统计。

### 执行事实(全部epoch级实证)
| 项 | 值 | 证据 |
|---|---|---|
| 点火 | 1797314185 IGNITE oracle=OFF确认 | /tmp/nightdogfood-ba0d-d1.log |
| 批次 | 6/6轮 bt=SUCCESS ocr=PASS cargo=PASS,全程panel=OFF | 同上R1-R6行 |
| 轮周期 | 543-552s(间隔480+执行63-72s) | 相邻R行epoch差 |
| 注入R3 | 1797315245 presses=2 final=On | /tmp/inject-noise-d1xm.log |
| 检出R3 | 1797315276 NOISE-EVENT——**延迟31s** | 两log交叉 |
| 注入R6 | 1797316887 presses=2 final=On | 同上 |
| 检出R6 | 1797316915 NOISE-EVENT——**延迟28s** | 同上 |
| 收官 | DONE+RESTORE-OK+VOL-RESTORE target=20 final=20/150 | 日志尾三行 |
| timeout二刀 | 白昼窗首次履职零ABORT(等待需求~1630s裕度充足) | 零ABORT行 |

### keeper三题·白昼stratum首答
1. **注入精度**:2/2命中(事件驱动watch白昼稳定性pass)——夜间timeout脱靶根因(轮周期等式)
   在压缩尺度不发作(480+63=543s轮周期对timeout 2040s裕度更大),白昼簇天然规避该洞;
2. **检出延迟**:31s/28s——与夜间27/28s**分布一致**(跨stratum首发稳健性证据阳性,n=4小样本);
3. **重断言压数**:presses=2/2——连同夜间2/2累计n=4全为2,奇偶态双平台同构加重,
   白昼-夜间无漂移迹象。**若后续stratum持续一致=keeper机制对doze/热状态不敏感的稳健性证据**。

### bench副产品(p2提案,真机xm白昼屏On态)
bench-e2e 30样本/臂:dump p50=61ms mean70.8(n=30 valid_xml)/shot p50=148.2ms jpeg_valid/
tap对照表click2.3× dump5.4× shot1.2×(vs baseline-u2.json静态基线)。
**诚实登记**:数值低于历史10.1×叙事——但基线跨设备/跨条件不可直比,登记为趋势门数据点非回归判词;
屏Off态shot零样本实证:bench需屏On(已执行屏On测量→屏Off复原,昼夜纪律合规)。

### 合规终态(ps级)
- xm:音量20/150(基线还原命中)/powerMode=Off/bt=1/零批次进程残留(runner+injector双退出);
- 五发射器执行前全活体(执行前ps核验在案),收官复验见ledger;
- 架构观察:runner尾轮后多睡一个interval才DONE(设计内,夜批亦然)——白昼簇时间预算须计入。
