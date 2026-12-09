# 产品边界声明:panel-off 无人值守自动化(2026-12-09,p3/t2)

## 适用场景(明写)
panel-off 是为**无人值守后台自动化**设计的形态:夜间定时任务、
无人操作的长时循环、卧室/口袋等「用户不看屏」场景。
MVP 验收(hw+xm 双平台 3/3)证明的是这个场景下的能力,不多不少。

## 硬性边界(用户必读)
### ①盲屏警告
panel-off 期间**屏幕对你是盲的**:若你在 panel-off 期间拿起手机,
按键可能点不亮屏(WAKEUP 键不复活 panel-off 已实测)——
这不是故障,是设计语义。**解除方式:电源键(若实测可复活)或
agent power(2)或重启**。正在用手机的场景请勿进入 panel-off。
### ②解耦语义
panel-off 与系统 wakefulness 解耦:系统 Awake 而 panel 灭。
依赖屏幕的系统行为可能变质:光学指纹解锁(需局部高亮)、
人脸解锁屏幕补光、AOD 逻辑——panel-off 期间这些路径未经语义验证。
### ③xm 无感不完全(背屏发光项)
Mi11Ultra 形态 xm 有 126x294 背屏,power(0) 只关主屏,**背屏恒 On**——
夜里背屏仍发光,「无感」在双屏设备上不完全。
(双属性登记:攻击面=无感破绽;机会=背屏可作无人值守状态指示通道。
backlog:agent power 遍历 ids[] 全关,一行改动。)
### ④自我防范声明
我们批判过 MIUI halfon「用户无法归因」的设计——同样的陷阱适用于
我们自己:panel-off 若让用户在不知情下进入,就是同一个病。
**进入 panel-off 必须是显式动作,解除路径必须文档化**,本条即履约。

## doctor 蓝牙双锚登记(MIUI)
MIUI 蓝牙设置层语义与 hardware 层可分裂(halfon 教训):doctor 蓝牙
检查项需双锚——`settings get global bluetooth_on`(设置层)+
`dumpsys bluetooth_manager`(hal 层),单锚在 MIUI 上不可信。
