# pilotdroid v0.11.2 —— 验证基础设施微批 + W2a OCR 资产入库

**本版无运行时行为变更**——CLI/serve 二进制与 0.11.1 逻辑等价(仅一处 doc 注释归位)。发版载体:spike 验证链四件修复+W2a OCR 引擎对拍资产入库。

## 修复(验证链,ledger §67)

1. **install-smoke 发版闸假绿洞关闭**:`PILOTDROID_SERIAL` env 兜底+SKIP 四处响亮化+设备腿缺失 FAIL 化——无设备环境静默全绿出门的场景结构性不可能(0.11.1 全链实测 9/0 实证)。
2. **u2suite 前置态断言闸**:并发占用 pgrep 检测/设备在线/电源态三道 fail-fast(exit 2)——假 verify-agent 进程/离线 serial 活体拒跑实证。已知边界:pgrep -f 全命令行匹配存在编辑器自匹配假阳性(fail-closed 安全方向,ledger §70)。
3. **fixture-doctor 双竞态修复**:MIUI 安装门 tap-verify-retry——修复期猎获真因:首拍注入在对话框窗口焦点迁移窗内被吞(enabled=true+bounds 稳定+坐标正确仍 USER_RESTRICTED,非时间门控);加 LBE review late-emergence 两拍连无判据。端到端复跑两页 LBE 连穿+fixture 恢复实证。
4. **screencap 副屏污染收口**:exec-out 直取 PNG 路径加 magic 校验,小米副屏警告污染不再 masquerade 为成功。

## W2a OCR 引擎对拍(spike 资产,ledger §69/70)

- **harness APK 入库** `spike/ocr-harness/`:canvas 直绘零 a11y 语义(活体 5 壳节点 0 文本)+ZCOOL QingKe HuangYou/KuaiLe 美术体(OFL 1.1 合规),参数化矩阵自动生成,ground truth 机精确(文本+bounds+role+font);
- **冻结语料** `spike/ocr-corpus/` 29 帧:24 harness+5 Shattered Pixel Dungeon 生态抽查,两判别特征占比 100%/100%;
- **选型决策:rapidocr 3.x(PP-OCRv6 small)单引擎双操作点**——速态(0.5x+det480+nocls)268ms/menu 76.4% 过 500ms 硬线,质态 1057ms/menu 85.4%;tesseract 12 配置矩阵全灭(最高召回 9.8%)出局;ML Kit 三证据死(microG shim+27KB jar 形态+架构错配);云 VLM 定位出局(隐私/边际成本/延迟方差/离线死,未跑基准诚实声明);
- W2b 输入:感知周期预算重估 ~0.5s 可达;
- 复核两增量(§70):83.7% 为 IoU 严格口径(建议 W2b 并列检出/落点两口径报告);onnxruntime 线程竞争假设待补测;语种×字体维度未交叉(英文像素体生态抽查行待补)。

## 诚实档(残余)

- doctor retry 路径依赖偶发竞态再现,修复后仅 attempt-1 即中场景活体通过,retry 触发未活体实证;
- pgrep 自匹配假阳性 nit 未修(fail-closed 方向可接受);
- 复核自报链:t4/t5 复核本身无再上一级复核。
