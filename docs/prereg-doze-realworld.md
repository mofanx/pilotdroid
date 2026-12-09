# 预注册:doze态真实场景panel-off持久性实验(2026-12-09冻结,p3/t1)

## 假设与空白
8h批次(在轨)生态位=USB连接+30min wake循环喂养+静默设备——
**恒Awake下的持久性**。真实部署(编排下沉后)无host轮询续命,
设备按自然节律入doze——**doze态panel-off行为完全未测**,这是
autonomous叙事落地前最关键的效度空白。

## 设计:双臂对照(同设备分夜或双设备并行)
- **臂A(无wake循环臂)**:入panel-off后纯监测,零任务零WAKEUP零交互
  8h——设备按自然节律休眠;采样走adb只读(dumpsys不唤醒);
- **臂B(有wake循环臂,即现批次同构)**:30min任务循环对照——
  若双臂衰减曲线一致=wake喂养对持久性无影响,现批次结论可外推;
  若臂A早夭/臂B持久=**wake循环是panel-off的生命维持系统**,
  编排下沉设计必须内建periodic touch或接受doze态死亡的现实。
- 刺激臂候选(第三臂,可选):panel-off期间`cmd notification post`
  测试通知/模拟闹钟,判决「真实刺激是否复活panel-off」——
  复活=真实用户场景(消息不断)panel-off无意义,产品场景收敛到
  纯静默环境;不复活=场景泛化成立。

## 判决映射(写死,防事后解释权)
| 观测 | 判决 |
|---|---|
| 臂A全程8h Off | doze不杀panel-off——autonomous叙事成立,编排下沉无附加义务 |
| 臂A入doze后X时内复活 | 记录X=自然寿命;编排下沉需周期touch间隔<X或声明场景限定 |
| 臂A READFAIL主导 | adb/doze读径死亡——实验无效需重设计(设备端daemon采样必要性反证) |
| 刺激臂复活 | 产品场景限定为静默环境,文档明写「有通知的日用机不适用」 |
| 刺激臂不复活 | 泛化成立,真实任务(用户票选)可上马 |

## 点火前置闸(与测量就绪闸同级)
1. 臂A点火前必证:拔掉唤醒源清单=空(任务循环停/手工操作禁);
2. oracle采样间隔15min同现批次(可比性);
3.  silent纪律:无涉声步骤;关屏不锁屏纪律:VD-scoped不适用(主屏panel-off是本实验对象本身,豁免登记)。

## 【补款v2,2026-12-09 t6:行2真洞实修——doze进入oracle标定后写死】

### doze进入oracle(emulator标定证据在档)
**读径**:`adb shell dumpsys deviceidle | grep -m1 mState`
**判读**:mState=ACTIVE=未入doze;mState∈{IDLE_PENDING,SENSING,LOCATING}=
过渡中;mState∈{IDLE,IDLE_MAINTENANCE}=**深doze在位**(正态);
mLightState轨读light doze(浅睡,可选第二信号)。
**标定证据(emulator正态制造,2026-12-09)**:
`dumpsys deviceidle force-idle`(shell权限可及)后mState: ACTIVE→IDLE
实测翻转——读径有效性+状态机可达性双验证,正态制造合规。
**反直觉定鉴(标定的意外收获,防错读)**:`mWakefulness`在force-idle
深doze下**仍=Awake**——wakefulness轨**不能**作doze oracle!
(§304判别程序若用wakefulness判doze属读错径,特此更正——
该程序本意是判wakefeeding非doze,语义不冲突但措辞防混。)
**方言风险声明**:emulator标定结论外推xm/hw需点火前各读一发
mState基线(ACTIVE应可读)——读不到=该设备方言待钉,不点火。

### 双臂判决映射补行(原表追加)
| 观测 | 判决 |
|---|---|
| 臂A全程mState=ACTIVE | doze从未进入=实验生态位错误(查USB/充电抑制)——数据无效,先修生态位再重跑 |
| 臂A入doze后panel-off仍Off | **核心阳性**:自然节律下panel-off存活——autonomous叙事最强证据 |
| 臂A入doze时刻与panel复活时刻重合(±30min) | doze是panel-off杀手——编排下沉需周期touch或场景限定 |

### USB生态位前置决策(点火闸行)
臂A目标是自然休眠——但USB连接(充电)抑制deep idle。
点火前决策二选一:①wireless adb(adb tcpip)拔线跑——最真实但
adb wifi稳定性成新变量;②USB保持+声明「充电态生态位」——
结论限定词加一等。**未决策不点火**。

## 【补款v3,2026-12-09 t8终审增量:mStayOn生态位重解读】
t7/t8双重复验实证:xm stay_on_while_plugged_in=**15**(全插类型),hw=**7**——
恒Awake是**用户配置决定**(开发者选项充电不休眠),非仪器污染、非wake喂养。
因果澄清:mStayOn=true生效时wakefeeding候选**因果惰性**(设备本就不睡,
喂不喂无差别)——候选①排他性坐实,②无需排除实验。
**对doze实验的生态位冲击**:若产品主场=「插电常开卧室设备」(mStayOn用户群),
doze场景本就不存在于该生态位——doze实验服务的生态位是「不插电/无stay-on
配置」用户。**点火前决策行(补款v2 USB闸)追加第三选项③:明确声明实验服务
哪个生态位**——若只为插电常开主场,doze实验可降级为低优先级甚至裁剪,
避免为不存在的场景烧测量预算。此决策依赖用户产品意图,登记待裁。
