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

## 【v4全量重构,2026-12-09 t1:三象限化+仿真拔电臂——判据钉死再点火】

### 用户指令锚点
「插不插电都要考虑,USB和无线调试都需要完全支持」——doze实验**不可裁剪**
(实名撤销上午降级倾向登记);服务象限=Q3(无线+电池)。

### 实验臂重构(原双臂升级为象限臂)
- **臂A(Q3主臂)**:无线adb连接+仿真拔电(`dumpsys battery unplug`——
  p1机关采纳:系统行为层全套按电池态走,物理插线但免除人工;
  **末态`dumpsys battery reset`复原纪律写死,违例=测量伦理事故**);
  无wake循环纯监测8h,设备端日志守护自记录(adb断链死数据照记);
- **臂B(Q1对照臂)**:USB+插电+现批次同构(30min任务循环)——已完成批次即臂B数据,
  不重复跑,直接引用(测量经济学);
- **臂C(刺激臂,可选)**:臂A基础上叠加`cmd notification post`定时通知,
  判决真实刺激杀伤力。

### 点火前置闸(机械可执行逐行)
1. 无线adb打通且reboot持久性标定完成(无线化spike出口=本实验入口);
2. 设备端日志守护在轨验证(采样连续性proof——无守护不点火,adb死结无解);
3. 仿真拔电正态制造验证:`dumpsys battery unplug`后读`dumpsys battery`
   plugged状态翻转+`dumpsys deviceidle`行为变化至少一项可观测——
   仿真保真度存疑则降级为真拔电(需用户一次性配合,登记待裁);
4. deviceidle mState方言基线:目标设备读`mState`非空(emulator标定证据
   在档§308,xm/hw点火前各读一发);
5. doze进入oracle:守护log内`dumpsys deviceidle mState`与powerMode同刻采样——
   mState∈{IDLE,IDLE_MAINTENANCE}=深doze在位(§308补款v2判读表不变)。

### 判决映射v4(写死)
| 观测 | 判决 |
|---|---|
| 臂A守护log含≥1次mState=IDLE且期间powerMode连续Off | **核心阳性**:doze不杀panel-off——Q3自治叙事成立 |
| 入doze(mState转IDLE)后powerMode转On | doze是杀手,转折时延入报告——编排需AlarmManager保活(生死劫spike结论联动) |
| 臂A全程mState=ACTIVE | 仿真拔电保真度不足——降级真拔电臂重跑 |
| 守护log缺口>30min | 守护自身存活性不足——设备端守护设计需加固(CPU挂起猜想佐证) |

## 【补款v5,2026-12-09 t7:判决映射两真洞修复+t6生死劫架构联动】

### ①清醒态复活补映射行(数据焚毁炉堵死)
原表无映射态:臂A设备清醒(mState=ACTIVE)期间powerMode转On——
doze从未进入但panel照样复活,四行映射无一覆盖=数据无判可落。
**补行(插入判决映射v4首行,优先级最高——先查清醒复活再谈doze)**:
| 观测 | 判决 |
|---|---|
| mState=ACTIVE期间powerMode转On(清醒态复活) | **doze无罪反证**:杀手另有其人(系统扫描/wakelock自养/背屏机制)——复活时刻上下文(前后各行idleState/wakefulness+守护log相邻样本)必须入报告,doze假设降级为次要候选 |
全覆盖自检:powerMode∈{Off,On}×mState∈{ACTIVE,过渡,IDLE}+READFAIL+守护缺口——
任意观测组合必有行可落,无映射态清零。

### ②行3 mStayOn因果分流(因果单跳修复)
原行「臂A全程mState=ACTIVE→仿真拔电保真度不足」为单跳归因——
但mStayOn=true(stay_on_while_plugged_in≠0,xm实测=15)时设备本就不睡,
与拔电仿真保真度无关,混淆死刑。**分流重写**:
| 观测 | 判决 |
|---|---|
| 臂A全程mState=ACTIVE | **先分流再归因**:读`settings get global stay_on_while_plugged_in`——(a)≠0且生效=mStayOn生态位污染(配置抑制sleep),实验前须`settings put`置0或声明排除该配置用户群;(b)=0仍ACTIVE=仿真拔电保真度不足——降级真拔电臂重跑。不分流直判=因果单跳方法病 |

### ③t6生死劫架构联动修订(AlarmManager死刑传导)
t6判决(§314):framework径死(systemMain冒名者exit137双机)+wakelock径全灭
(Permission denied)——**AlarmManager/wakelock保活路线死刑定案**,
R2 timerfd成Q3唤醒头号种子。映射行2原判词「编排需AlarmManager保活」作废,
**修订**:「doze是杀手」结局的架构含义=设备端daemon必须内建
**timerfd-R2唤醒策略**(非AlarmManager非wakelock),daemon设计要求传导至
autonomous-orchestration-design:v1协议daemon骨架需补「唤醒源=timerfd」
设计约束登记(实装属后续任务,本文档仅登记传导义务)。
**前置注意**:USB adb自阻睡(SuspendBlockers=4,t6结构性发现)意味Q1象限
USB连接本身抑制suspend——臂B(Q1)数据不证doze相关问题,仅作panel-off
持久性对照;doze一切结论只能出自臂A(Q3无线)——无线臂升格**唯一有效臂**。

### ④机械可执行性终审(每行oracle/读径/判读三问)
| 行 | oracle何物 | 读径何在 | 判读何规 |
|---|---|---|---|
| 清醒复活行 | powerMode转On×mState=ACTIVE同刻 | 守护log同刻双列 | On出现且mState≠IDLE族即命中,首行优先查 |
| 核心阳性行 | mState=IDLE在位×powerMode连续Off | 守护log mState列+powerMode列 | ≥1次IDLE样本且窗口内零On |
| doze杀手行 | mState转IDLE后powerMode转On | 同log时序相邻样本 | IDLE首现时刻与On首现时刻±30min内重合 |
| 全程ACTIVE行 | mState恒ACTIVE | log mState列+settings分流读径 | 先读stay_on置否再归因(分流写死) |
| 守护缺口行 | 相邻样本ts差 | log ts列 | gap>1800s即命中,缺口本身=CPU挂起佐证 |
五行三问齐备,机械可执行性过审。READFAIL情形由守护本地落盘天然免疫
(adb死数据照记),残留风险=守护自身死亡=行5覆盖。

## 【补款v6,2026-12-09 t9:二维全覆盖终补——t8翻案连锁+观测死区灭绝】

### ①过渡态复活错分类实修(洞1)
v5首行判读规「mState≠IDLE族即命中清醒复活」把**过渡态**
(IDLE_PENDING/SENSING/LOCATING——设备正在进入doze的过程中)复活
错并入「doze无罪」——归因方向性错误:进入过程本身可能就是杀手触发器。
**实修**:过渡态复活**单列一行,禁止并入任何无罪/有罪行**:
| 观测 | 判决 |
|---|---|
| mState∈{IDLE_PENDING,SENSING,LOCATING}期间powerMode转On | **归因不明行**:doze进入过程杀手候选——既不得计doze无罪亦不得直计doze杀手;复活时刻+前后过渡态驻留时长入报告,样本累积后再归因(单次不定罪) |
清醒复活行判读规同步收窄:mState=**ACTIVE**(严格等值)方命中。

### ②时间维死区灭绝(洞2)+立法传导
v5「±30min内重合」窗口制造了>30min延迟复活的**无映射死区**——
而维护窗触发/慢杀机制恰在该量级,最有信息量的观测类落地无门
(§311洞1同族复发犯第三次)。**补行**:
| 观测 | 判决 |
|---|---|
| mState入IDLE后>30min powerMode转On | **延迟杀手行**:维护窗/慢杀机制候选——仍属doze杀手族但时延证据强度弱于±30min行;时延分布本身就是core deliverable,逐样本登记 |
窗口语义修正:±30min/**>30min只调制归因强度分级,不得决定有无行可落**。
**立法传导(测量就绪闸补款6.6,已入AGENTS.md)**:判决映射禁止用
时间窗/状态窗制造无映射区——交付前须做维度全覆盖举证(观测窗死区检查)。

### ③settings put remedy法条冲突声明(一句话立法)
「stay_on置0」属设备写态,与xm零写态登记冲突——**优先序:实验期零写态优先,
remedy仅在owner显式批准并登记后执行,非机械动作**;无批准则绕行:
声明排除stay-on配置用户群(结论限定词加一),实验照样可点。

### ④timerfd传导更正(t8翻案连锁,errata级)
v5「timerfd成Q3唤醒头号种子」基于已翻案的§314判决——**撤回单向传导**。
t8复跑实证(§317):framework listener径**复活**(Looper.prepareMainLooper→
systemMain→createPackageContext("com.android.shell")归属墙绕过→
ELAPSED_REALTIME_WAKEUP listener双机命中,漂移3ms/38ms)。
**更正后架构约束**:唤醒源选型=开放二选一——timerfd原生径(内核级最净)
vs listener-shellctx径(纯java零native依赖),各有代价,daemon设计
不得预设单径;残留未知(listener型inexact深doze defer行为)登记待Q3实测。
v5节③相应段落以此为准。

### ⑤二维全覆盖举证(终审硬性交付)
状态维×时间维全矩阵枚举(powerMode转On的归因去向):
| mState\时延 | 即刻~30min | >30min |
|---|---|---|
| ACTIVE(严格) | 清醒复活行(doze无罪反证) | 同行——清醒态复活无时延语义,一律同行 |
| 过渡态(PENDING/SENSING/LOCATING) | 归因不明行(单列不分时延——过渡态本身短寿命,时延无操作意义) | 同左 |
| IDLE/IDLE_MAINTENANCE | doze杀手行(强时延证据) | 延迟杀手行(弱时延证据,维护窗/慢杀候选) |
| 守护缺口/READFAIL | 行5守护缺口行(adb死数据照记,落盘天然免疫) | 同左 |
全覆盖举证:2(On/Off中On才有归因需求)×3(状态族)×2(时延档)=
12组合——Off态无归因需求(持久=阳性),On态6组合行行有落,零无映射区。
