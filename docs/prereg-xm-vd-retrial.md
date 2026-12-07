# xm scrcpy VD死刑复核:分支判决预注册(2026-12-07,先commit后测——ms_d41d0b63)

## 背景
xm「VD触摸通道死亡」判决基于自建VD实现的阴性(VD27证伪链)。
§280 hw scrcpy VD阳性(284树+注入活)+§281 SpikePower panel-off径通后,
死刑是否适用于「scrcpy式标准VD」成为开放问题。
**本复核同时覆盖panel-off xm同构验证**(验收项④合并设计,一份实验两份证据)。
## 前置闸门(缺一不可,缺=实验不得点火)
1. halfon窗满收割完成+读数归档(蓝牙写态解禁);
2. passive终收割完成;
3. 探针全程**禁触蓝牙域**——实验仅涉launcher/显示域。
## 实验设计(零quota)
xm上依次实测三径,每径采[树nodes×pkg×注入回声×mWakefulness]:
- A径:SpikePower panel-off(spw.jar已repo化);
- B径:scrcpy --turn-screen-off VD(对照组,若A已通则B仅作机制对照);
- 注入回声靶:launcher可点图标(实验时dump选定,坐标入档)。
## 分支判决映射(写死,2×2穷尽)
| A径panel-off | 判决 |
|---|---|
| 树完整+注入活 | **xm panel-off autonomous径通**——xm关屏自动化死刑当庭翻案,
  panel-off成双平台统一架构,B径scrcpy永久降级为对照备案不再必要 |
| 树残缺/注入死 | **MIUI对setDisplayPowerMode有阉割或语义差异**——
  xm关屏能力判死终审(autonomous径),tethered(B径)价值重估,
  产品文档按「xm亮屏/亮度0径+hw panel-off径」双轨分层写明 |
| 探针本身异常(反射链FAIL/invoke exception) | **仪器无效不作判决**——
  如实登记异常,不作任何能力推论,修复后重测 |
## 引用纪律
无论何分支:n=1 OEM对(EMUI/HyperOS),不得外推「Android普遍」。
