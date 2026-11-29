# ADR-009: OCR 宿主集成形态——python sidecar + 可选 extra

状态:已决策(W2b,2025-11-29) | 前置:W2a 引擎选型(rapidocr 3.x,ledger §69)

## 决策

**python sidecar 常驻进程 + `pilotdroid[ocr]` 可选 extra**。

serve 按需惰性 spawn `python3 -m pilotdroid.ocrsidecar`(首个 `ocr:true` 调用),
stdio JSON-lines 协议,引擎一次加载摊销到会话生命周期。sidecar 缺失时
诚实降级:正常 describe 输出 + `ocr.available:false` + 可行动 hint,
**绝不回退 tesseract**(W2a 12 配置矩阵实证最高召回 9.8%,死引擎,
伪可用不如显式缺席)。

## 候选与否决理由

| 候选 | 否决理由 |
|---|---|
| ort-rust 嵌入式(onnxruntime rust binding) | 模型管线重构成本:rapidocr 的 det/rec/cls 前后处理(crop/resize/norm/ctc decode)需在 rust 重写对齐,任何偏差 silently 改变 W2a 对拍钉线;且 onnxruntime native lib 进二进制=全用户背 ~100MB 重依赖,无论用不用 OCR |
| 每次调用 spawn python 一次性 | 引擎加载 2-4s/次,感知周期预算(≤1s)直接死刑 |
| 必选依赖进 base install | 零隐式重依赖原则——onnxruntime+opencv+numpy 合计 ~200MB,自动化核心用户不该背 |
| 回退 tesseract 兜底 | 9.8% 召回的"可用"是假可用,诚实缺席优于伪降级(与 usage 面 dumpsys 解析不做同一哲学) |

## 分发诚实前置

- **PyPI 用户**:`pip install 'pilotdroid[ocr]'` 一键,sidecar 模块随包装入,透明;
- **brew/纯二进制用户**:cli 不内嵌 python——需系统 python3 + `pip install 'pilotdroid[ocr]'`。
  hint 文案如实告知,不做隐式自动安装(网络+环境副作用);
- 无 python3 环境:`ocr:true` 输出 `available:false`,其余感知面无影响。

## 协议契约

```
→ {"png": "/abs/path.jpg", "mode": "fast"|"quality"}
← {"items": [{"text","conf","x0","y0","x1","y1"}], "latency_ms", "mode"}  | {"error"}
首行 {"ready": true} 为就绪握手;EOF/非 ready 首行=不可用
```

预处理:sidecar 内 0.5x LANCZOS(W2a 实证大字号美术字质量零损失),
bounds 乘逆比回原分辨率——**输出即截图像素坐标系,调用侧零换算**。

## 双操作点(ledger §69 数据)

| mode | 配置 | 延迟 | menu 召回 |
|---|---|---|---|
| fast(默认) | det_limit_side_len=480 + no cls + 0.5x | ~270ms | 76.4% |
| quality | 默认 det + cls + 0.5x | ~1050ms | 85.4% |

`ocr_mode` 参数逐调用可配,引擎实例按 mode 缓存(双实例内存 ~40MB 可接受)。
