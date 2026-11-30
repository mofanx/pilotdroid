# pilotdroid v0.15.0

## W5 错误语义可行动性升级(三类,纯信息增广非破坏变更)

AI agent 靠错误信息自纠正——失败路径才携带新字段,pass/命中语义与检查
逻辑零改动,正确路径**零 token 税**:

1. **`verify_after` 失败结构化 actual vs expected diff**:text/exists/absent
   check 失败时携带 `expected`/`actual_texts`(同一 fresh dump 惰性提取,
   全失败 check 共享,去重,单项≤40 字符、总≤400 字符)与 `near_miss`
   (与实际文本互为子串即标——文本细微错字是最常见失败形态,bare
   `pass:false` 无法区分「写错字」与「进错页」);state check `found:false`
   恒携 `near_candidates`(部分 match 键命中前 2 元素 {text,class,bounds}
   摘要,空数组=真不在的诊断信号)。
2. **stale 错误上下文快照**:`tap_index` 等快照消费失败时报文携带差异
   类型三分(`diff=pkg|layout|element`)、触发元素最后已知状态
   (`target={text,class,bounds}`)与恢复指引(「re-observe with
   describe_screen/list_elements, then retry with fresh index」)——
   迁移类型+元素身份+行动指令三要素一线齐。
3. **OCR 低置信降级建议**(阈值 conf<0.85,W2a 对拍语料经验分界):
   `tap_text` OCR 命中低置信时结果携带 `confidence_note`;零命中报错
   候选附 conf 并末尾带 `hint`(`exact:false` 子串/quality 模态两条出路,
   仅 OCR 面——树面精确匹配无 conf 概念,不强行统一稀释信号);
   `describe_screen` OCR 低置信占比>30% 时顶层携带 `ocr_quality_note`。

### 活体自纠闭环实证(华为/小米真机,构造失败场景)

- 验错一字文本→`near_miss` 命中→改验正确文本→pass(独立复核复现:
  验「更多 WLAN」触发 near_miss,对照组真不在文本正确阴性零误报);
- HOME 后 tap_index 旧快照→报文三要素→re-observe+fresh index 恢复;
- harness 靶场 tap_text 错字零命中→候选 conf 列表(`商店 conf=1.00`
  居首)+hint→凭候选首位 tap 命中→OCR 再感知确认闭环;
- 高置信命中(conf=1.00)**无** confidence_note——零 token 税行为正确。

## 测试基建

hermetic shadow sidecar conf 注入基建(PYTHONPATH 影子模块无真 rapidocr
依赖,CI 可移植)——cli test 64→**69/69**。

## 兼容性

纯信息增广:所有新字段仅现于失败/低置信路径,pass 路径输出逐字节不变;
无 MCP 工具增删(仍 41 工具);agent.jar 零改动。
