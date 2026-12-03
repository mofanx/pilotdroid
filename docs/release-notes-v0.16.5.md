# pilotdroid v0.16.5

连接韧性列车:断连透明重建(opt-in)+long_press_drag 原语补全。

## Added

- **long_press_drag 原语**(Rust client/facade 面)——host 侧组合单连续手势:
  DOWN→dwell 静止 MOVE(hold 窗)→插值 drag→UP,wire 本载任意点序列零 agent
  改动。华为实机三证:dwell 长按入多选/单手势非点击/wallcost 1.23s≈composition
  1.20s(复核零复用重实现独立重现)。注:本版为库面原语,CLI/MCP 曝光面未开。

## Fixed

- **断连级联放大器斩断(python SDK 行为面,opt-in)**——agent 单控制连接语义
  下瞬态断连(USB/adbd 层抖动)使旧会话尸化,此后所有调用级联失败
  (u2suite 华为 33×BrokenPipe 签名实证)。新增 `Agent(auto_reconnect=True)`:
  失败后透明重建,只重建不重放守幂等,下一发起步即新连接。**默认关**——
  自动重建与 §4.8 顶替语义本质互斥(客户端无法区分瞬态死与被顶替死,
  顶替场景重建=僵尸复活乒乓,verify stream_stop 回归实证后设计裁量);
  单会话 harness 域(u2shim 等)已显式开启。修复后华为 u2 全程
  BrokenPipe/ConnectionError 双零(438s 原始日志),verify 双机
  stream_stop/client_replace 全绿。

## 验证基线(本版电池)

- verify-agent:小米 49/0/0,华为 43/0/6(回归对 client_replace/stream_stop 双钉绿)
- frozen-v1 小米 11/11;u2-xm 24p/8s;touchstone 双机 rc=0;
  awdrive AudioRecorderRecordAudioWithFileName 双机 PASS
- 华为 frozen-v1 环境级联谱系(permissioncontroller 前台劫持)为既有
  非产品回归面,见 ledger §141/§143

## 升级

```sh
brew upgrade pilotdroid          # macOS/linux homebrew
pip install -U pilotdroid        # python 面
```
