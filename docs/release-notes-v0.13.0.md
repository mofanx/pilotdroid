# pilotdroid v0.13.0 — tap_text 原子闭环 + 验证链加固

**feature minor**:OCR 盲区动作面补齐——`tap_text` 单感知原子闭环工具;
盲驾验证链轮询化加固。

## 新增

- **`tap_text`**(第 39 个 MCP 工具)——一次 dump(+可选 OCR scan)内完成
  文本匹配与点选:**不消费快照,跨调用 TOCTOU 结构性不存在**。
  - `exact`(默认 true)全串匹配 / false 子串;多命中=歧义拒动并列出
    匹配候选(点错比点不到更糟);零命中列出可见文本助纠错;
  - `ocr:true` 经 rapidocr sidecar 扫描——**ocr_only 元素(游戏/画布文本,
    i:None 不进 tap_index 空间)由此获得唯一动作面**,W2b 盲驾闭环从
    「手工组坐标+手工再感知」三步坍缩为一次调用;
  - 活体实证:干净态 `tap_text 背包 ocr:true`→hit 反馈 OCR 再感知命中,
    负例/歧义拒动诚实(ledger §77)。

## 验证基础设施

- `blinddrive-ocr.py` 裸 sleep(600ms) 单点采样→**轮询重感知**(hit 即退,
  6s×4 采样窗)——横幅动画时序赌博消除;
- 复核轮钓出并登记:harness 靶场 hit 横幅无过期机制+blinddrive 无 reset
  =残留横幅假阳性窗口(§77)——校正版(force-stop 每跑重置)实证 9/10,
  修复列下批;
- ledger §76-78:微批全档/t3 复核/AndroidWorld 双悬念裁决(条件性子集 GO)。

## 升级

```
pip install -U 'pilotdroid[ocr]'   # PyPI
brew upgrade pilotdroid            # tap
```
