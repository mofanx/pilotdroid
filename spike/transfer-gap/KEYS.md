# transfer-gap 密钥/配额路径(§146 t1)

## 现状(2025-12-03 实测)
- **Gemini free-tier**:文本/多模态合并 20 次/日。多模态单发 smoke 实测
  `429 ResourceExhausted`——当日配额尽。端点本身可用(非密钥无效)。
- **OpenAI key**:401 无效(历史遗留,勿再用)。
- **XAI**:无现成 wrapper,未接。

## 求钥路径(用户侧)
1. **Gemini 提额/付费**:Google AI Studio → 升级计费计划,free 20/日→
   paid 1500/日量级,`GCP_API_KEY` 或 `GEMINI_API_KEY` env 注入即生效
   (hello_run.py 已端点无关化,`TRANSFER_BACKEND=gemini` 默认);
2. **OpenAI 兼容端点**:`TRANSFER_BACKEND=openai TRANSFER_MODEL=gpt-4o`
   +标准 `OPENAI_API_KEY`——Gpt4Wrapper 走 OpenAI 兼容协议,
   任意兼容代理(base_url)亦可;
3. **预算纪律**:无论何 key,`TRANSFER_DAILY_BUDGET`(默认18)硬闸在线,
   烧穿拒跑——测量设计须按预算数学排产(通路级对照 1 题×3 目标
   ≈3-8 次/跑,单日产能上限诚实可算)。
