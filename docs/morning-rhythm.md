# 晨间三步仪式(修-测日循环节律 v1,2026-12-10立法)

dogfooding的复利在节律:夜里测→白天修→次夜验。每日晨间三步,半小时内机械执行完毕:

## ①收割判门(10min)
1. 读 `/tmp/nightdogfood*.log` 收尾行:DONE/RESTORE-OK缺一=基建账异常立案;
2. 逐轮行判门:bt/ocr/cargo 失败→先查基建健康链(adb通/agent活/log连续),
   基建异常判基建账(trial作废),基建健康查复现性判产品账(三门分账铁律,v4);
3. NOISE-EVENT计数+注入轮对照:spec含诱发臂时,**注入后轮无NOISE-EVENT
   =检出链失效=仪器invalid,当夜数据封存**(中止触发器条款);
4. ndjson追加一行(date/device/trials/failures/off/on/tier/noise_events/
   cluster_id)——夜簇口径,禁把trials当独立样本。

## ②triage(10min)
产品账bug→当日修复任务立案(进mission);基建账→反哺基建修复排队;
测量无效账→测量伦理审查触发。全绿则如实登记「判门空转」——空转也是产出。

## ③反哺+当夜预备(10min)
修复项进当日mission;go/no-go清单逐项核验(spec-lint/方言闸/压底/背屏处置/
owner);点火窗墙钟挂轨登记owner+fallback。

## 执行登记
- 2026-12-10 首夜执行:收割§326(16/16全绿判门空转+gate_void注解);
  triage无产品账;反哺产出=方言修复/注入器v2/nd-report serial化(§329)。
