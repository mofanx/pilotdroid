# Shizuku 路径评估(用户问询响应,§214,2026-12-05)

## 结论先行:**pilotdroid 架构下 Shizuku 边际价值近零,不引入;VD-a11y 伴生路线已更优**

## Shizuku 是什么
用户态 app 引导以 adb/root 身份(UID 2000/0)常驻一个特权服务进程,向其他 app 暴露
binder 级系统 API 代理。核心价值场景:**无 PC 环境下,设备上的 app 获得 shell 级能力**。

## 为什么 pilotdroid 不需要
| Shizuku 卖点 | pilotdroid 现状 |
|---|---|
| shell 级权限通道 | **host adb 本身就是 shell(UID 2000)通道**——能力完全重合 |
| binder 直调免文本解析 | serve.rs 已 binder/命令混用;文本径有校验层纪律(W3) |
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
