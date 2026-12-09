# 编排下沉设计:从tethered到autonomous(2026-12-09,p3/t2)

## 现状盘点:tethered编排的真实形态
product_loop 的编排心脏在 host(python进程),经 `adb forward tcp localabstract`
socket 下发指令,oracle 回读同样走 adb shell。**整条链路的命脉是 USB/adb 连接 +
host 进程存活**——8h 过夜实证里 READFAIL 标记就是为这个脆弱性打的补丁。
已知脆弱点(全部实证过):
1. adb/usb 夜间掉线/重枚举→采样空列(READFAIL 补丁只解决判读,不解决断裂);
2. host suspend/进程被杀→编排全停(uptime 戳只解决归因,不解决中断);
3. 任务 spec 在 host 文件系统——设备端无任务概念,断连即失忆。

## 目标架构:daemon 在设备,host 只下发+收割
```
┌─────────┐   ①下发任务spec(一次性)   ┌──────────────┐
│  host   │ ────────────────────────► │ 设备端daemon  │
│ (编辑器/ │                            │ (agent内任务   │
│  收割机) │ ◄──────────────────────── │  守护循环)    │
└─────────┘   ④收割报告(任意时刻,可断线重收) └──────────────┘
                     ②③设备端自治:sense→act→oracle→本地日志
```
核心性质:**host 断开不影响任务执行**——daemon 在设备端跑 spec 循环,
结果写本地 ring log(/data/local/tmp/pilotdroid/tasklog/),host 随时
重连收割。panel-off 过夜场景下 host 甚至可以休眠——测量仪器第一次
与测量对象同寿。

## 迁移路线图(三阶段)
- **阶段A(现状→已具雏形)**:agent 已有 watch/watch_arm 异步原语——
  证明设备端自治循环技术验证过(观看-点击守护在设备端跑);
- **阶段B(任务协议下沉)**:agent 新增 T_TASK 原语——接收 spec JSON,
  设备端解释执行(sense/act/oracle 循环+本地日志),host 只读报告。
  spec 格式不动(与 product_loop 同构),执行引擎从 python 移植到 Java;
  工程量估计:agent +300行,协议 +2 opcode(TASK_SUBMIT/TASK_REPORT);
- **阶段C(存活保证)**:daemon 重启韧性——agent 死亡后的任务恢复
  (app_process 被杀则任务随灭;需探索 watchdog 或系统级存活钩子,
  spike-only 红线内)。

## 设计要点
### 权限模型
设备端 daemon 继承 shell uid 能力集(与现状一致,零权限增量)——
蓝牙翻转等设置层操作已在白名单内;超出 shell 能力的任务天然拒止。
### 任务协议
spec JSON 增加 `schedule` 字段(间隔/次数/截止时间),oracle 判定
逻辑下沉;**fail-fast 与 ABORT 守卫语义必须与 host 版逐位一致**
(否则同一 spec 双引擎双判据=口径分裂,第五代同族病温床)。
### 存活性边界(诚实声明)
app_process 无系统级存活保证——MIUI 杀后台/内存压力均可灭 daemon。
阶段C 前,autonomous 叙事必须带限定词:**「连接自治」非「进程不死」**。
这与 passive 收割的 48h 限定同款诚实。
