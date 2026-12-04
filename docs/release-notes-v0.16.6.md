# pilotdroid v0.16.6

感知稳定化+连接卫生列车:settle opt-in 参/long_press_drag MCP 曝光/forward 两趟收割。

## Added

- **settle opt-in 感知静止闸**(`describe_screen`/`tap_text` 新参 `settle`
  +`settle_budget_ms` 默认 2000)——感知动作前截图哈希轮询(150ms 间隔,
  两帧一致=静止),响应携 `settle:{ms,settled}` 透明税单。实证等级明记:
  冷启首发感知竞态场景的 **opt-in 缓解手段**——小米 T3 n=10 连跑中闸全部
  正常点火(264-869ms),端到端清零未达——残余败点归因经复核修正为:环境对话框干扰/
  艺术字 OCR 字符误识/感窗结构性饥饿三模式(ledger §153⑬),
  非 settle 闸责任域;静止态地板税 ~400ms,**注入路径零征税**;默认值永不倒向
  全量开启,倒向评估仅限冷启首发自动场景且须野外反馈触发(§152③)。
  建议用法:冷启动/转场后首个感知调用带 `settle:true`。

- **long_press_drag MCP 工具曝光**——v0.16.5 库面原语接入 MCP 工具面
  (工具面 42)。首注偶发单点失手 nit 在档。

## Changed(行为变更明示)

- **`setup` forward 卫生从 warn-only 升级为两趟 auto-reap**——首趟标记
  无连接孤儿入 `/tmp/pilotdroid-reap-candidates`(带时间戳),二趟只收
  「仍候选且年龄≥60s」者;恢复活连接者自动出榜。设计保守原则:宁留尸
  勿杀活——误判最坏后果为延迟收尸非误杀;established-connection 判据
  豁免在役会话(外籍基础设施 serve 实证保护正确)。动机:实测 295 条
  被杀会话泄漏 rules(±1.8 条/测试迭代)阻塞测量环境。发件前复核坐实的跨设备杀伤链
  已闭环:扫描/收割限定目标 serial(他机规则仅计数不动手)+套件锁
  在持期间 reap 整体降级 WARN-only 暂停——双臂实证(跨机标记归零/
  持锁 suspended/本机收割不回归)。

## 验证基线(本版电池)

- cargo fmt/clippy workspace 0 err/test 74 passed(全绿)
- settle 活体双臂:emulator MCP `settle:true→{ms:426,settled:true}`/
  off 臂字段缺席零税;touchstone T3 产品参 n=10(6p/4f,声索降级见上)
- auto-reap 三臂反例钉(华为):缝隙豁免/老龄精确收割/活 conn 存活全过;
  实战 18 条泄漏流中 1 reaped/17 pending 按设计运作
- L1 迁移测量双轨首数字(awdrive 15 题):小米 discriminating 8/9(88%)/
  华为 7/9(77%)/emulator 1/9(11%,svc→cmd fallback 修复后补跑定数)
  ——三端断崖主成分 OEM IA 适配+硬件抽象承接非能力回退;verify 空题
  口径已拆分双轨(discriminating 迁移率+zero-action 纪律维独立计,
  引用须带「IA表覆盖度成分不可分离」限定词§156)

## 发件执行清单(待用户确认后一键执行)

**sha 口径(单一化,§158捋顺)**:电池验证对象=工作区内容。执行顺序必须是
「先 commit 后 tag 再发件」——tag 与 release 引用的是 commit 后 sha,
电池验证的是同一内容(commit 仅赋名不改字节),不存在双重口径:
验证基线栏日期按 commit 日填写即语义闭合。严禁先 pull 他人改动再
build(会引入未验证内容)——发件窗内工作区冻结。

```
# ①版本号+commit(需用户确认发车后执行)
sed -i 's/^version = "0.16.5"/version = "0.16.6"/' Cargo.toml
cargo build -p pilotdroid-cli   # 刷Cargo.lock+二进制
git add -A && git commit -m "v0.16.6: settle opt-in+long_press_drag MCP+forward两趟收割"
# ②发件四面(参照v0.16.5链):tag→GitHub release(本notes为body)→
#   PyPI(若面及)→homebrew tap sha更新→MCP registry(若面及)
# ③agent.jar未动——AGENT_VER不变,免重编(核实:git diff HEAD --stat agent/)
```

**发件前最终核对单**:①电池全绿(本次复验结果见 ledger §157)②tag sha==commit sha
③notes 验证基线日期=commit 日 ④外籍 serve 6 例在役不受 setup 影响(实证在档)。
