# d2xm 白昼压缩簇第二簇报告(2026-12-15 傍晚)

## 判词:keeper行为维度部分可复现(检出/presses一致),压制维度仪器死亡confound作废——但捕获了比一簇数据更值钱的仪器链缺陷

### ★头条:这不是keeper行为发散,是测量仪器死亡——且死亡对测量完全隐形
1. **死因链实证**:xm agent在d1后bench时代(~15:10)后死亡——agent.log mtime冻结1797318118,
   全log零crash/exception痕迹;d2全程(17:08-18:09)零session写入=agent整批已死;
2. **静默机制**:reassert_off系fire-and-forget(`>/dev/null 2>&1`+`except:pass`双吞),
   power(0)连接异常零痕迹——R3-R6八发重断言全是空操作,日志无一字异常;
3. **反证排他**:R3噪声后panel连续27min ON——曾疑DPC复燃竞态(注入keyevent真电源路径vs
   reassert SF反射不对称);鲜活agent对照实验:power(0)0.3s灭+12s稳Off——**当前白昼态
   suppression完全健康,复燃假说否决,死亡假说成立**;
4. **轮测全绿假象**:bt/ocr/cargo全PASS因它们不走agent——批次功能测量与keeper仪器
   共用一个进程却无健康监护,死亡只在panel维度显影。

### keeper三题·白昼第二答(分维度判)
| 题 | d2答 | 与d1/夜间对照 | 判词 |
|---|---|---|---|
| 注入精度 | R3命中;**R6作废**(注入时屏已连亮27min,baseline违例,presses=2是在亮屏上拨动) | d1双命中 | 部分成立——机制无过错,上游污染 |
| 检出延迟 | R3=30s | d1=31/28s;夜间=27/28s | **一致——跨stratum可复现性第二次阳性** |
| 重断言压数 | presses=2(注入器侧) | 累计6/6全为2 | **一致——奇偶态三平台跨stratum零漂移** |
| (第四维)压制 | **仪器死亡confound,行为数据作废** | d1/夜间压制履职 | 不可比——不得引用为keeper压制失败证据 |

### 仪器链缺陷登记(本簇真正产出,按收益排序)
1. **reassert无回读无重试(高危)**:fire-and-forget设计使agent死亡完全隐形——
   最低成本修复:reassert后2s oracle复读,失败记REASSERT-FAIL行+补压;今夜n5同构暴露(在案登记);
2. **reassert走裸agent_client绕开恢复梯子**:facade梯子本会透明重拉agent(926ms级实证),
   但runner的reassert/inject路径用裸client——梯子能力在,接线不在;
3. **agent死亡根因未归因**:零crash痕迹+MIUI后台清扫候选——xm入役注册表应加
   「agent存活哨兵」维度(进程存活不等于socket可连,需双向核验);
4. **注入-压制路径不对称**(keyevent真电源 vs SF反射)——本次非致因但是结构性不对称,
   复燃竞态在原理上存在,值得一次专项对照标定(非今日洞)。

### 合规终态(epoch级)
- 批次收官:1797328940 DONE+RESTORE-OK+VOL-RESTORE 20/150命中;
- xm终态:音量20/150/屏Off(实验后终态)/agent已被梯子复活(pid8031,活体——对今夜n5是正面状态);
- ndjson第6行独立stratum入账,note字段完整携带confound声明——**账不粉饰,off/on=2/4标注为仪器账**。
