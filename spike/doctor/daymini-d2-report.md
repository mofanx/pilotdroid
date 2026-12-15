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

## 附录A:xm时钟漂移归因探针(t4,纯只读,2026-12-15 18:10)

### 判词:当前无漂移——device-host差-2s(≈adb往返测量噪声内);今晨「差4h」观察按6.5条款判**测量伪影(单路径阴性附排除清单)**,非真实时钟缺陷

### 实证矩阵
| 探针 | 读数 | 含义 |
|---|---|---|
| epoch双端近同时对比 | device-host=**-2s**(含~1-2s adb执行往返噪声,真偏移≈0±2s) | 当前同步健康 |
| auto_time / auto_time_zone | **1 / 1** | 自动校时双开 |
| persist.sys.timezone | Asia/Shanghai(telephony国家码cn推导,score=3) | 时区正确 |
| time_detector时钟设置史 | **全史仅1次Set system clock:开机同步2026-12-09T13:33:57Z**——此后零纠偏事件 | 时钟自开机连续无跳变 |
| NTP刷新节律 |  entries间隔~18h,网络池pool.ntp.org活跃,uncertainty 11-145ms | 校时链健康 |
| 机制约束 | mSystemClockUpdateThresholdMillis=1000——偏移>1s的suggestion即触发纠偏 | **4h级偏 survives 在机制上不可能**——必被下一次刷新修正且留痕 |
| uptime | 5天20h(开机≈12-09 21:33 CST,与唯一校时事件吻合) | 长期在线未重启 |

### 今晨「差4h」观察的排除清单(6.5条款义务)
- ✅已排除「真实漂移后被NTP纠正」——纠偏必在time_detector留「Set system clock」事件,开机以来仅1次;
- ✅已排除「当前持续漂移」——直测-2s;
- 残余最可能:**原观察为测量伪影**(读数对偶错误/UTC与CST渲染错位/不同时刻量对比)——原命令上下文不可重建,方向性判词不影响;
- 不可完全排除但极低概率:某种不经time_detector的瞬时错乱自愈——无机制候选,按存疑不引用处理。

### 测量卫生风险定界
1. **时钟漂移敞口(量级重估)**:不是4h级而是**秒级**——NTP刷新间隔~18h×晶振漂移(~1-4s/天上界),
   刷新间自由走动有界;设备端时间戳(logcat/file mtime)入证据链时误差预算按**±5s**计而非小时级;
2. **真实残余风险①**:网络长时间中断→自由走动无界——但设备在册为常连测试机,风险低;
3. **真实残余风险②(更隐蔽)**:NTP纠偏是**跳变**——设备墙钟不单调,跨设备亚秒对齐或时长测量
   若用设备墙钟会被跳变污染;纪律建议:跨端对齐用host时戳或elapsedRealtime,已在案实践一致;
4. **正面会计**:agent.log mtime epoch与host可比性**成立**——d2仪器死亡解剖的mtime证据链
   (1797318118≈15:01 host)不受时钟confound污染,该解剖结论反而被本探针加固。
