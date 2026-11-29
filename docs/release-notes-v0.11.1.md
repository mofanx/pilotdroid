# pilotdroid v0.11.1 — 遗留项收编 patch：注入面关闭+类型契约+钉测根治

W1 发件后复核链产出的修复批，无新功能。

## 修复

- **CLI 包名注入面关闭**——`agent app-start/app-stop/app-current` 收敛至 facade `Device` 复用，`valid_pkg` 白名单校验覆盖 CLI 全入口（复核活体实证：注入四变体全拒、正路径零漂移）；附带红利：sdk 门控改 getprop 纯 adb 探测；
- **serve `usage_stats` packages 错形显式报错**——传字符串/非字符串元素不再**静默降级为无过滤全量返回**（隐私敏感面放大风险，v0.10.0 既存），改为明确错误信息；正例数组与缺省行为不变；
- **usage 窗口校验钉测根治**——`resolve_usage_window` 抽纯函数+9 真断言（原钉空转只测常量）；
- **fixture-doctor 安装确认链**——MIUI `继续安装` 点按加 transient 布局稳定闸（两拍同 bounds 才点）+clickable 优先，恢复路径端到端实证；
- 工程：`&mut T` 毯子 AdbTransport 转发 impl（一次性调用复用 facade 不割连接）。

## 诚实档（已知残余）

- fixture-doctor 的 **LBE flush 涌现竞态**未修（首查负即退，late-LBE 可能漏 flush——复核实证，修复方向已入 ledger §65）；doctor 系开发态工具非发件面，攒入下批；
- `usage_window` doc comment 归属错位（一行移动，下批）。

## 验证

交叉复核双向成环：t1 实装自测 cargo 128/0；t4 独立复核逐项活体核销（注入四变体/serve 正反四例/doctor 端到端）——详见 ledger §64-65。
