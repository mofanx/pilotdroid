# spike/ocr-corpus —— W2a OCR 引擎对拍冻结语料（永冻）

**生成于 2026-11-29，入库后不再变动。任何对拍/回归必须跑同一批文件而非重新抓帧。**

## 构成（29 帧）

| 子集 | 数量 | 来源 | ground truth |
|---|---|---|---|
| `harness_s*.png` + `.gt.json` | 24 | 自建 ocr-harness APK（小米 ba0d072d, 1440x3200）| **机器精确**：文本+bounds+role+font 随帧落盘 |
| `eco_spd_*.png` | 5 | Shattered Pixel Dungeon v3.2.5（华为板 CFE6R, 2560x1600 横屏）| 无机器 GT——生态抽查行定性对照用 |

## 两特征占比（判别性门槛，p2 验收第一问）

- **a11y 缺席：29/29 = 100%**。harness 实证 5 nodes/0 texts（壳节点零语义）；SPD 实证 **0 nodes/0 texts**（比蛋仔 3 节点更纯）；
- **非标准字体：29/29 = 100%**。harness 全部 ZCOOL QingKe HuangYou/KuaiLe 美术体+描边+阴影+旋转；SPD 全部像素体/手绘体渲染。

## harness 矩阵参数覆盖

stroke{1,3,5} × noise{0纯色,1渐变blob,2粒子噪声} × size{32,48,72sp} × contrast{0高,1低} 拉丁采样 24 帧，
每维度全值域覆盖。菜单项(role=menu)为「可点菜单项检出率」口径，noise role 为噪声落点口径。

## license 合规

- **ZCOOL QingKe HuangYou / ZCOOL KuaiLe**：SIL Open Font License 1.1（见 `spike/ocr-harness/assets/fonts/OFL.txt`）——OFL 允许嵌入/再分发，字体文件随 harness 入库合规；
- **Shattered Pixel Dungeon**：GPLv3（源码）——本语料仅含**游戏画面截图**用于测试评估，属合理使用范畴的测试材料，不再分发游戏本身；截图不含任何用户隐私数据；
- harness APK 源码+构建链：`spike/ocr-harness/`（手工工具链 build.sh，无 gradle 依赖）。

## 用法

```bash
# 重新生成 harness 语料（仅在 harness 本身迭代时——新语料须换目录版本化）
bash spike/ocr-harness/gen-corpus.sh <serial> spike/ocr-corpus
# 评分（OCR 结果 <stem>.ocr.json 放同结构目录）
python3 spike/ocr-harness/score.py spike/ocr-corpus <ocr_out_dir> --per-frame
```
