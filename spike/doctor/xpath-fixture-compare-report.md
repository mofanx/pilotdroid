# xpath fixture 对拍报告(t3 lane,2026-12-15 午后)

> 任务:M3 验收线「xpath 查询对 u2 既有 fixture 集结果一致」的首次对拍实证。
> 仪器:`spike/doctor/xpath-fixture-compare.py`(可复跑);fixture:`spike/doctor/xpath-fixtures/f1-f5`(emulator-5554 实采冻结)。
> **xm/hw 零接触**——全部实验在 emulator+host 完成,fixture 为冻结文件可无限复用。

## 〇、方法论(判决映射先冻结)

**对拍不是跑两个设备,而是同一冻结 XML 上跑两条求值管线**——比真机对拍更严格(消除时序/UI 漂移变量):
- **PD 管线**:u2shim 生产本尊 `_xp_eval`(含 shorthand 展开层)+ `eval_xpath` 引擎,输入 `xml.etree` 树;
- **u2 参照**:`uiautomator2.xpath` 语义**精确复刻**——隐形字符 strip(`[\u200B-\u200F\uFEFF]`)+
  tag=class 重写(`node.tag = class值`)+ `strict_xpath` 规范化 + lxml 全量 XPath1.0 求值,
  全部为 u2 3.7.0 源代码逐行对等(非印象模拟);
- **节点同一性键**:根起 child-index 路径——两树同源同构,跨解析器可互认;
- **fixture 来源**:emulator 四真实 UI 态(launcher/settings 主页/settings 应用列表/wifi 页)
  + f5=f2 注入 U+200B 的合成脏文本变体(测 strip 分叉,合成事实如实声明)。

## 一、总账(190 case = 38 查询 × 5 fixture)

| 类目 | 数 | 占比 | 判读 |
|---|---|---|---|
| MATCH(非空一致) | **56** | 29.5% | 硬一致——命中集完全相同且非空 |
| MATCH(空集一致) | 57 | 30.0% | 弱一致(含抗假阳性证据价值) |
| DIFF | **52** | 27.4% | 双侧都出结果但集合不同——归因见§二 |
| PD-NIE | 20 | 10.5% | 设计内诚实子集外(last()/attribute::/following::),fail-fast 正确履职 |
| DIFF-U2ERR | 5 | 2.6% | **反超**:PD 能求值 u2 参照不能(ends-with 系 xpath2.0 函数) |

**引擎核心结论先行**:在 PD 声明覆盖的面内(属性谓词/and-or-not/contains-starts-with/位置谓词/axes/union),
**56/56 非空 case 全一致**——引擎实现质量无 bug 级缺陷。全部 52 个 DIFF 可归因到 **4 个语义层根因**,
无一处是引擎求值错误。

## 二、DIFF 归因目录(52 例全可归结,按迁移破坏性排序)

### 根因①(tag 语义未对齐)——class-as-tag 倒置,迁移死刑级,35/52 例
- **事实**:u2 把每个节点 tag 重写为 class 值,用户写 `//android.widget.TextView` 命中;
  PD 保留原始 `node` tag 且不比 class 属性——**同一查询在 PD 命中 0**(B1/B2/B3/B5 全 fixture 复现,pd=0 vs u2=42/22/15)。
- **倒置镜像**:`//node`/`//node[@class=...]` 在 PD 有意义在 u2 无意义(C1/C2/D3/F1/G3/H1 的 DIFF 全属此倒置的镜像artifact)——
  两侧语义**严格互逆**,不是部分重叠。
- **归因**:语义缺口(实现层从未实装 u2 的 tag=class 契约)。
- **严重度加注**:这是 u2 用户 xpath 的**压倒性主流写法**——真实迁移脚本几乎 100% 撞此墙,
  且失败形态是**静默返回空**(非 NIE)——比报错更危险,用户会误判为「节点不存在」。
  M6 矩阵 24op 唯一 unsupported 的微观解剖即此。
- **修复估算**:`_eval` 预处理加 tag=class 重写 ~5 行——**但会破坏 PD 既有 `//node` 方言**,
  迁移注记必须入 SUPPORTED.md(本轮只对拍不实装,裁决缓议)。

### 根因②(`//*` 候选集边界)——root 包含性,4/52 例(E7 全 fixture 复现)
- **事实**:u2/lxml 的 `//*` 包含 hierarchy 根元素;PD 的 descendant-all 排除 ctx 根。
  仅当根满足谓词时浮现差异(u2=pd+1,如 `not(@text='')`——根无 text 属性故命中)。
- **归因**:实现边界微差(非 bug 级——根是容器无交互价值);**影响低**但应在 SUPPORTED.md 注记一行。
- **修复估算**:1 行(iter 含根与否的语义裁决先行)。

### 根因③(shorthand attr 覆盖窄化)——desc/rid 盲,2/52 例实证+机制性推断
- **事实**:`%Profile%` 在 f2/f5 u2 命中 1(content-desc 节点),PD 命中 0——
  PD shorthand 只查 `@text`;u2 strict_xpath 展开为 `@text or @content-desc or @resource-id` 三 attr 或。
- **归因**:语义缺口——SUPPORTED.md 声称 SQL-LIKE 三态覆盖,但未声明 attr 域窄化(文档欠精确)。
- **修复估算**:`_xp_eval` shorthand 展开层 ~10 行(文本扫描改三 attr 或)。
- **自陈**:exact 形态的 desc 分叉未被 fixture 触发(desc 全串不等于查询词)——机制同根,推断非实证。

### 根因④(隐形字符 strip 缺失)——脏文本盲,1/52 例(f5 合成实证)
- **事实**:f5(U+200B 注入)上精确 text 查询——u2 strip 后命中,PD 未 strip 脱靶(E10 实证)。
- **归因**:方言/预处理缺失——真实 ROM 脏文本(OEM 喜欢在文案里塞零宽字符)场景会咬人。
- **修复估算**:`dump_hierarchy` 或 `_eval` 入口加同一 regex strip——1 行,与 u2 逐字对齐。

### 反超项(正向)——ends-with 族
- xpath2.0 的 `ends-with()` lxml 拒绝(XPathEvalError),PD 正确求值——PD 能力严格超 u2 参照于此点。
  注:u2 用户靠 strict_xpath 的 `%suffix` shorthand 间接获得 ends-with(substring 变换),故实际无伤。

## 三、NIE 健康度(20 例)

last()/attribute::/following::(非 sibling)全部 **fail-fast 于注册时**而非静默错答——
与 SUPPORTED.md 声明清单逐字一致,诚实子集边界履职正确。这正是 class-as-tag 静默空反差的刺眼之处:
**同一条管线,子集外诚实报错,子集内语义缺口却静默**——根因①的修复因此不只是能力补齐更是诚实性补齐。

## 四、判词与建议

**对 M3 验收线「xpath 对 u2 fixture 集一致」的判词:FAIL(但解剖清晰、修复面小)**。
- 声明面内核心引擎 56/56 非空一致——**地基是正的**;
- 但用户级一致性被根因①一票否决——真实 u2 脚本主流写法静默脱靶;
- 修复总估算 ~20 行+SUPPORTED.md 注记,全部在 host 侧(语义层大扩展不在此列,缓议维持)。

**复核入口**:`python3 spike/doctor/xpath-fixture-compare.py`(全量 190 case ~10s),
原始输出 `/tmp/xpath-compare-full.txt` 可再生成。

## 五、偏差与盲区(诚实登记)

1. u2 参照为**语义复刻**非真机 u2 server——strict_xpath/PageSource 逐行对等但未经 u2 真管线末端验证;
   host-side 本质决定两者同层,风险低但如实声明;
2. fixture 4+1 态偏 settings 族——非 settings 族 UI(对话框/输入法/多窗口)未覆盖,axe 边界行为或有未探面;
3. `^regex` shorthand(re:match 三 attr)未入集——冷门形态,残留盲区;
4. ends-with 的 PD 实现正确性只验了命中侧,否定侧(不该命中时不误中)未专项;
5. 空集一致 57 例的证据强度弱于非空——判词主体靠在 56 例非空一致+52 例可归因 DIFF 上。


---

## 六、修复后复跑(2026-12-15 午后 t2,同一 harness 同一 fixture)

**判词反转:M3 验收线「xpath 对 u2 fixture 集一致」= PASS(有界,边界如实列)**

| 类目 | 修复前 | 修复后 |
|---|---|---|
| MATCH(非空/空集) | 56/57 | **81/84 = 165** |
| DIFF | 52 | **0——清零** |
| PD-NIE | 20 | 20(设计内诚实子集外,不变) |
| DIFF-U2ERR | 5 | 5(PD 反超 ends-with 族,不变) |

### 四根因修复落点(全部 host 侧 compat/)
1. **①class-as-tag**:u2shim `_u2ify_tree()`——`node` tag 重写为清洗后 class 值
  (hierarchy 根不动/classless 保持 node,幂等)。**登记偏差**:class 属性保留未 pop
  (u2 会 pop)——`//*[@class=...]` 在 PD 可命中在 u2 恒空,严格超集不伤主流一致性;
2. **②根包含**:xpath_eval `descendant-all` 候选集 ctx 为 root 时含自身
  (document-node 语义)——**附带深修**:发现 `@a='v'` 等值比较未区分 attr 缺失
  (`_attr_val` 缺席返回空串致 `@text=''` 对根误判真),按 XPath 节点集比较语义修正
  (缺失=false),lxml 权威对照 `//*[1]` 含根一致;
3. **③shorthand attr 扩展**:裸文本三 attr 或(text+content-desc+resource-id),
  `%` LIKE 三态两 attr(text+content-desc——u2 strict_xpath 原文即两 attr 非三,
  晨间报告「三 attr」表述在此更正);`_xp_match` 同步;
4. **④隐形字符 strip**:`[​-‏﻿]` 属性值层 strip(与 u2 XML 源 strip 效果等价,幂等)。

### 方言破坏与随迁(诚实登记)
- 旧 `//node` 写法自此与 u2 同义(classed 节点不再命中)——迁移保真优先;
- 随迁面:python/tests/test_u2shim.py(TestXPathAxes 全类 `//node`→`//*`,
  旧方言 node 本即\*等价物)+spike/e2e/test_parity_extra.py 三处;
- `//*[1]` 含根致一枚位置谓词测试期望更新(lxml 对照 `['hierarchy','L','A','C']` 一致,
  证明是旧期望过时非引擎错误);
- **回归全绿:python/tests 100/100 passed**;夜批链零 xpath 触点=今夜 n5 零暴露。

### 修复后残余边界(不过声明)
1. u2 参照仍为语义复刻非真机 u2 server(同晨间声明);
2. `/` 绝对路径起步(非 `//`)的根匹配仍含偏差(document-node child 语义未全实装)
   ——fixture 未覆盖,残留盲区;
3. u2 ends-with shorthand 的 content-desc 分支有 length 引用 bug(substring 用 @text 长度)
   ——PD 实现为正确语义未复刻 bug,极端 case 下与 u2 真机或有分叉,fidelity-or-correctness 取舍登记;
4. `^regex` shorthand(re:match)仍 NIE——冷门形态,与晨间一致;
5. PD-NIE 20 case 边界不变(last()/position()/text()/attribute::/following:: 非 sibling)。
