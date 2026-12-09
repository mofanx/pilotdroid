# 预注册:AlarmManager-under-shell 生死劫 spike(t6,2026-12-09)

## 问题
shell uid(2000,app_process 常驻进程)能否注册**穿透深doze的唤醒闹钟**
(setExactAndAllowWhileIdle 等价径)——Q3 自治架构的生死劫:
CPU 在深 doze 挂起,Handler.postDelayed 全部冻结,daemon 定时器若无
闹钟径=architecture 死。

## 三分支判决(先commit后实测,事后不得移门)
| 观测 | 判决 |
|---|---|
| **支A**:深IDLE下闹钟在计划时刻±60s内触发 | **可行**——Q3自治架构活,daemon唤醒径=exact-alarm,编排下沉无架构级障碍 |
| **支B**:SecurityException/到点不触发/维护窗也不触发 | **闹钟径死**——降级判决二选一:wakelock持有(成本量化spike排队)或host/设备轮询降级,编排下沉叙事加重大限定词 |
| **支C**:触发但延迟>60s或仅在IDLE_MAINTENANCE窗触发 | **exactness降级**——任务调度精度须按维护窗节律设计,spec需含doze容忍字段 |

## 实验程序(机械写死)
1. **正态对照(探针有效性闸)**:无doze态下注册闹钟120s——不触发=probe-invalid,
   本spike整体无效不得判决(防幽灵标定陷阱);
2. force-idle入深doze(`dumpsys deviceidle force-idle`),mState=IDLE确认(读径已标定);
3. 注册 ELAPSED_REALTIME_WAKEUP exact+allowWhileIdle 闹钟,120s;
4. host等180s,读设备端落盘触发日志(测量自治:触发时刻设备自记非host观察);
5. **末态复原纪律**:`dumpsys deviceidle unforce`必执行,违例=测量伦理事故;
6. 设备序:emulator先行,**emulator阳性须hw复验方定案**(emulator电源模拟
   保真度存疑——emulator阴性同样须hw复核防误杀);xm全程零触碰。

## oracle
设备端落盘日志的触发时间戳 vs 计划时刻——无host观察依赖。
