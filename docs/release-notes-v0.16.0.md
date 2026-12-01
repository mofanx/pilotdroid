# v0.16.0 — 注入间断可行动性注释(2025-12-01)

## 新增

- **`tap`/`long_click`/`swipe` 部分注入 `injection_note`(W5 语义扩展,纯增广)**:
  注入事件数低于手势契约时附成因说明(系统 input dispatcher 转换窗丢事件,
  跨 OEM 实证,im/uia 双通道皆然)+「待页面稳定重试+重感知」行动指引;
  pass 路径零字段零 token 税。配套 spike 面 awdrive 重试机制实战救火在案
  (ledger §98/§100)。

## 验证

- hermetic 单测 2/2;fmt/clippy 零告警;cargo test 70/70(t1 执行者报);
- 闭环验证电池:见 ledger §101(frozen-v1/u2suite/verify-agent/regression-pin/awdrive/ocr-touchstone);
- 独立复核:§100 五维判决(放大实验速率定量存疑诚实入档,方向与实战救火证据充分)。

## 兼容性

纯增广非破坏:无新字段消费义务,旧 client 零影响。
