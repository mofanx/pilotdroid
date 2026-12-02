# pilotdroid v0.16.4

注入修复列车:long-press 系统级效果根修——agent 注入循环墙钟调度。

## Fixed

- **注入循环墙钟调度(long-press 系统级效果根修,agent 行为面)**——
  inject 手势合成循环的 t_ms 从纯时间戳升为真实墙钟调度,对齐 adb input
  语义。此前 long_click/长按手势事件序列在系统 input dispatcher 转换窗
  丢失长按语义——同坐标对照实证:agent 注入 events=11 视觉无多选,
  adb input swipe 同参数正常入多选(华为录音机)。修复后 long-press
  系统级效果生效,AndroidWorld AudioRecorderRecordAudioWithFileName
  双机 FAIL→PASS(华为 33.0s/小米 27.2s 独立复跑确认)。单/多指针
  两路径同修。
- fixture-doctor 验证面批量修复:early-OK 首跑态核验(不再验安装态即退)、
  forward 建链 hoist、pm grant 批量预授、跨 OEM flush 泛化(MIUI/HarmonyOS
  双谱系)、agent 不可达响亮化、a11y 冻结重连缓解、argv 零位置参护栏。

## 验证基线(本版电池)

- verify-agent:小米 49/0/0,华为基线见 ledger §126 附;
- regression-pin PASS;ocr-touchstone/ frozen-v1/u2suite 见 ledger;
- agent.jar sha256 见 SHA256SUMS.txt——**与 v0.16.3 资产的 jar 不同**
  (v0.16.3 系修复前旧 jar),升级即得修复。

## 升级

```sh
brew upgrade pilotdroid          # macOS/linux homebrew
pip install -U pilotdroid        # python 面
pilotdroid-cli -s <serial> setup # 重部 agent(jar 已更新)
```
