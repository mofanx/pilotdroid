# Shizuku 路径评估(用户问询响应,§214,2026-12-05)

## 结论先行:**pilotdroid 架构下 Shizuku 边际价值近零,不引入;VD-a11y 伴生路线已更优**

## Shizuku 是什么
用户态 app 引导以 adb/root 身份(UID 2000/0)常驻一个特权服务进程,向其他 app 暴露
binder 级系统 API 代理。核心价值场景:**无 PC 环境下,设备上的 app 获得 shell 级能力**。

## 为什么 pilotdroid 不需要
| Shizuku 卖点 | pilotdroid 现状 |
|---|---|
| shell 级权限通道 | **host adb 本身就是 shell(UID 2000)通道**——能力完全重合 |
| binder 直调免文本解析 | **app_process 任意Java-as-shell已实证**(vdmake/VdProbe调hidden API建VD——能力上界与Shizuku UserService同);serve.rs命令径有校验层纪律(W3) |
| 免 root 装特权 app | 我们无 root 需求;a11y 伴生走官方权限链更干净 |
| 重启后需手动 adb 重启服务 | 反正测量时 host adb 必连——存活优势归零 |

## 关键判据:a11y 能力 Shizuku 给不了
无障碍服务授权**不在 shell 能力面内**(设计即用户同意闸)——Shizuku 无法代授。
而 xm 实证(§214):shell 直写 `settings put secure enabled_accessibility_services` 在 MIUI
无 root 生效,重授权零手动——**Shizuku 要解决的授权问题已被更轻路径消解**。

## 安装免确认?
MIUI AdbInstallActivity 拦截发生在 package manager session 流程内,Shizuku 走同一 PMS
binder——**大概率同源被拦**,未经实证的收益不值得引入新依赖。

## 安全成本
引入 Shizuku=攻击面+1(特权服务常驻+用户再授权一个高权 app),供应链信任链+1环。
zero-dependency 原则下,仅当未来出现「无 PC 纯设备端自主化」产品形态时再复议。

## sctrl 注记
用户提及设备已有 sctrl 应用可作关屏兜底——实测原生 shell 链(keyevent POWER/SLEEP+
WAKEUP+dismiss-keyguard)三端已通,discipline.sh 建制化,**sctrl 不需引入**;
未来若 OEM 封堵原生径,sctrl/内化实现再议。

## 对抗复核补评(§216独立挑战后修正)

原评估两处薄弱,特此修正——结论不变,论证加固:

### ①「能力面重合」原论证错位
原文以「serve.rs binder/命令混用」对价 Shizuku 的 binder 直调——这不构成对价:
Shizuku UserService 的能力上界是**以 shell 身份跑任意 Java/JNI**。真正的对价是
`app_process`——vdmake/VdProbe 已实证此径可调用 hidden API(createVirtualDisplay)、
任意 binder transact,**与 Shizuku UserService 能力上界严格相等**。重合结论成立,
但正确论据是 app_process 而非 serve.rs。

### ②遗漏的替代路径:Dhizuku/device-owner 轴
Shizuku 之外还有一条特权轴:**device-owner**(Dhizuku 一系)。DO 能做 shell 做不到的事——
包括**静默安装**(PackageInstaller 免确认,理论上是 MIUI 安装弹窗的解)。
评估后拒绝,理由:
-  provisioning 成本:`dpm set-device-owner` 要求设备无账号态(接近出厂重置),
   xm 在用机不满足;强制 provisioning=侵入性远超收益;
-  DO 是设备级全权托管,安全半径比 a11y 伴生大一个数量级;
-  收益仅省「一次性点一次安装确认」——成本收益完全倒挂。
登记备查:若未来产品形态转向「企业托管设备群测」,DO 轴再复议。

### ③无线调试设备自主模式
Android 11+ 无线调试可让 Shizuku 在设备端无 PC 自启——这是 Shizuku 唯一不可替代的
运营点(设备脱机自主化)。pilotdroid 架构为 host 驱动,该运营点不在需求面内;
若未来出现「手机揣兜里自己跑自动化」需求,此项是唯一翻案理由,余者皆不复议。
