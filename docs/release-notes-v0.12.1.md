# pilotdroid v0.12.1 — v0.12.0 + ocr extra 修复

**patch**:`pilotdroid[ocr]` 补 onnxruntime 直列依赖(0.12.0 extra 缺引擎——
rapidocr 3.x 将 onnxruntime 列为可选,pip 全新安装态实证抓获)。
以下为 v0.12.0 全量内容: — 视觉感知面:rapidocr OCR 融合 + W3 shell 校验层

**feature minor**:游戏/画布/GL 直绘等 a11y 盲区场景,OCR 感知链入正式面——
`describe_screen`/`screenshot_annotated` 新增 `ocr:true` 模式,rapidocr 引擎融合
画布像素文本为可点选元素;配套 W3 shell 注入校验层前置闸(本批挖出并闭合
四枚真缺口,含两枚复核轮活体命中)。

## OCR 视觉感知(ADR-009)

- **`describe_screen ocr:true`** — 截图→rapidocr→几何融合:画布/图像文本
  成为 `ocr_only` 合成元素(center 可点选),或回填无文本 a11y 节点 `ocr_text`;
  应答带 `ocr:{engine,mode,latency_ms}` 元数据;
- **`screenshot_annotated ocr:true`** — 图上 OCR 元素白框反色标注,
  编号与 elements payload 逐位一致(零 id 歧义);
- **双操作点** `ocr_mode`:`fast`(默认,稳态全链路 430-690ms,过 ≤1s 设计线)/
  `quality`(menu 检出 +9pp,~1.2s)——W2a 24 帧冻结语料对拍数据支撑;
- **诚实语义入档**(compat/SUPPORTED.md):ocr_only 无 stale-guard
  (像素漂移不可检测,动作后须重新感知)、无 `i` 索引仅 center 点选、
  编号空间三态关系表;

## 宿主集成形态(零隐式重依赖)

**python sidecar+可选 extra**:serve 惰性 spawn `python3 -m pilotdroid.ocrsidecar`,
引擎一次加载摊销会话级。**不用 OCR 的会话零成本零依赖**。

| 安装路径 | OCR 可用性 |
|---|---|
| `pip install 'pilotdroid[ocr]'` | 开箱即用 |
| brew/纯二进制 | 需系统 python3+`pip install 'pilotdroid[ocr]'`,hint 如实告知 |
| 无 python3 | `ocr.available:false`+可行动 hint——**无 tesseract 回退**(W2a 实证 9.8% 召回死引擎,假可用不如显式缺席) |

## W3 shell 校验层

统一校验层 `shellvalidate`(Rust)+`_check_pkg` 系(python)收口全部
shell 拼接点。**方法论实证:adb shell argv 形式零防护**(设备端拼单行 sh),
argv 与 f-string 等权,凡变参必校验。本批闭合四枚真缺口:
`app_start` activity 直通(t1)、`app_info`/`app_auto_grant_permissions` pkg 漏网(t1)、
`set_ime` ime_id+`screenrecord` time_limit 型混淆(t4 复核轮活体命中,t5 闭合)。

## 实证链(ledger §73/§74)

- **双机盲驾闭环**:harness 靶场(零 a11y 纯视觉 loop,小米+华为)+
  Shattered Pixel Dungeon 真实生态(华为横屏,教程推进语义闭环);
- **回归钉**:`spike/ocr-harness/regression-pin.py` 双态 PASS
  (fast 76.4%/err 5.6px/211ms,quality 85.4%/4.5px/547ms——24 帧 GT 自动评分);
- **线程竞争定论**:并发双实例劣化 2.3x,限线程无效——设计形态
  (单 sidecar 串行)天然规避,不设防入档;
- 校验层六变体端到端攻击全拦(`;/反引号/$()/newline/前缀掺杂`)。

## 升级注意

- `describe_screen ocr:true` 的 tesseract 集成**已移除**(换血 rapidocr)——
  原 tesseract 用户需改装 `pilotdroid[ocr]`;考虑到 9.8% 召回实为不可用态,
  判定无真实依赖者,按 feature minor 而非 breaking 处理;
- harness 靶场 APK 交互化:`spike/ocr-harness` 触控反馈闭环,永久 fixture。
