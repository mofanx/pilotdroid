# pilotdroid v0.11.0 — W1 对齐微批：CLI 对齐 + u2 补齐

双面增发：**CLI 9 个新子命令**（脚本/CI/cron 直连无 MCP 依赖）+ **MCP 4 个新工具**（34→38，u2 迁移高频三件套+折线手势）。

## CLI 对齐（§57-A）

`pilotdroid-cli agent` 新增：`usage-access`/`usage-stats`/`app-start`/`app-stop`/`app-current`/`press`/`set-text`/`exists`/`query`。

- usage 系透传 partial/retention 诚实字段——cron 查「蛋仔今天玩了多久」一类用例现在一条 shell 直出 JSON；
- app 系**纯 adb 零 agent 依赖**——fixture 脚本可在 agent 未起时使用；
- `press` 键别名表（home/back/recent/power/volume_up/volume_down/menu/search/enter/del）+数字 KEYCODE 直通；
- `set-text` 诚实语义：无焦点可编节点时 `NO_FOCUS` 明确报错，非静默假成功；
- **架构分界维持**：watcher/快照索引/stream 会话流仍 serve-only——有状态语义无一次性进程承载体，是设计不是缺口。

## MCP u2 补齐（§57-B P1）

- **`swipe_points`** — 多点折线滑动（u2 `d.swipe_points`）：host 侧弧长参数化匀速插值，wire 与 swipe 同通道，**agent.jar 零改动**（版本错位风险零）；
- **`app_install`/`app_uninstall`/`app_clear`** — pm 直通三件套，u2 测试 fixture 迁移高频依赖。

## 安全姿态（诚实档）

- `app_install` 的 `bypass_low_target_sdk` 为 **opt-in**（默认关）且按设备 SDK 门控——该 flag 仅存 API34+，盲传 API31 直接 binder 崩溃（华为实证）；
- MIUI 交互确认门禁：`pm install` 在小米会阻塞等 10s 倒计时对话框，超时即 `INSTALL_FAILED_USER_RESTRICTED`——行为与应对已入 `compat/SUPPORTED.md`；
- **注入校验双加固**：Rust facade `app_start`/`app_stop` 补 pkg 白名单（此前未校验）；u2shim python 面 `app_start/stop/uninstall/clear/wait` 同步镜像——adb shell argv 远端拼接实质是 sh 命令行，未校验 pkg 系 confused-deputy 注入洞（复核实证，本版闭环）。

## 验证

- 交叉复核双向成环：t1 CLI 复核 pass（CLI↔MCP usage 固定窗互证 4 bucket 逐字节一致）；t2 u2 复核 partial——挖出 u2shim 注入洞已修（python 79/79 钉测）；
- frozen-v1 盲驾基准双机复跑、u2suite verbatim+扩展钉双机、verify-agent 全绿（详见 ledger §57-61）；
- cargo 127/0、fmt/clippy/doc-drift 净。
