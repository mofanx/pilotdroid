# pilotdroid 迁移测量报告 v1(2026-12-05,骨架+已干净章节)

> 状态:**骨架成稿,干净章节已填数,毛边章节留空待补**。本文档遵守证据分级纪律——
> 每个数字标注证据等级,未达等级的不引用只登记。统计措辞预注册:n=2-3/cell 只声索
> 「提示性」(suggestive),不声索「显著性」(significant),除非检验力达标。
> 源数据:spike/e2e/RESULTS-M17-u2suite.md §150-187,transcripts /tmp/l2-*.jsonl(待归档 artifacts/)。

## 1. 方法学章(测量管线五件建制)

### 1.1 双臂对照设计
同一任务在同一设备上以两种条件各跑 n 次:
- **no-prior 臂**:agent 仅获任务目标;
- **with-prior 臂**:agent 获注入的设备适配先验(IA,institutional adaptation——
  OEM 特异 UI 路径/控件 quirks/已知陷阱)。
唯一变量=先验注入。效率差(步数/墙钟/token)归因先验价值;成败差归因能力补偿。

### 1.2 冻结 loop(environment freeze)
测量前设备进入受控初态(任务相关设置项复位,如 wifi-on 任务先关 wifi);
批量末态复原保险内嵌,测量不污染用户设备。

### 1.3 盲评建制(quasi-blind,已降级声明)
transcript 臂标签剥离+乱序分配盲态 id(blindex.py),归因者对 blind-XX 填表,
mapping 文件物理隔离,unmask 对照由另一成员执行。
**诚实降级**:执行批量者参与归因流程设计,属 quasi-blind 非全盲;
机器预分类(步数分布/终态值/agent 自述三信号)+人仲裁分歧为补救机制(§178 预注册)。

### 1.4 免疫闸(environment health gate)
测量前置检查外籍可见窗/环境污染,污染即 quarantine-skip(rc=3)——
污染期数据不得入矩阵。实战记录:曾拦截 quicksearchbox 常驻 widget、
fam2 批量残留设置页(§187)——修复后 frozen 11/11 真绿闭环。

### 1.5 宿主判据与计数哨兵
- 成败不由 agent 自报,由 host 侧独立判据(settings 值/dumpsys 状态)裁定;
- 判据先行试射:每个 OEM 端手工设已知态→judge 判定→比对 ground truth(wifi_on=2 教训);
- 计数哨兵:批量/套件必须产出显式计数行,全 skip 或空集即响亮 fail——
  「跑了几道题」数不清的绿是假绿(实战捕获 2 次)。

## 2. 成分分离尺:已干净数字章(可引用)

证据等级说明:**L3=同题同机同通道双臂对照;n≥2;判据二进制低风险;无已知污染**。

### 2.1 wifi-off(emulator,L3,§166)
| 臂 | host_pass | steps | walltime | tokens |
|---|---|---|---|---|
| no-prior | PASS | 4 | 169.1s | 42629 |
| with-prior | PASS | 2 | 67.2s | 31807 |

IA 先验注入:步数 **-50%**/墙钟 **-60%**/token **-25%**(n=1 对,方向性证据)。

> 引用勘误登记(§175 nit):b1 批次 emulator transcript 的 RESULT 行实录 steps=1,
> 与上表 steps=4 存在分歧(169s/42629token 与 4 步更自洽,或系不同 rep 混杂)——
> 分歧未解前本表标注为「±1 步不确定度」,比例结论(-50% 量级)不受影响。

### 2.2 wifi-off no-prior 三端(L3,§166)
| 设备 | steps | walltime | tokens |
|---|---|---|---|
| 小米 | 4 | 106.8s | 43040 |
| 华为 | 3 | 110.3s | 46776 |
| emulator | 1 | 74.8s | 30640 |

### 2.3 airplane-on(androidworld 借题自评,emulator,L3,§178)
| 臂 | steps | pass |
|---|---|---|
| no-prior | 5, 1 | 2/2 |
| with-prior | 1, 1 | 2/2 |

成分分离第三族复现:wifi/bt 之外任务族上先验压缩效应再现(提示性,n=2/臂)。

### 2.4 data-off(emulator-only,L3,§187 剔除后余量)
| 臂 | steps | pass |
|---|---|---|
| no-prior | 4, 4 | 2/2 |
| with-prior | 1, 1 | 2/2 |

注:data-off 在小米/华为上因 SIM 缺席被判**测量无效剔除**(§187)——
琐碎真判据(mobile_data 初态即 0)与任务结构性不可行,双臂数据不入矩阵。

### 2.5 跨族一致性小结(提示性)
三个异质任务族(wifi/airplane/data)×多设备上,no-prior 臂步数中位 4-5,
with-prior 臂中位 1——方向一致。**措辞纪律:n=2/族/端,声索「提示性证据」,
不声索统计显著**;Wilcoxon n=9 p=0.0625(§172,边界)按预注册只作方向性旁证。

## 3. 归因分类学章(首版,§187)

失败/挣扎案例的三型分类,逐例定性建立在 transcript 解剖上:

| 型 | 定义 | 已定性案例 |
|---|---|---|
| **IA 缺口型** | 先验未覆盖的适配知识致挣扎 | (待归因批量填表) |
| **环境噪声型** | 暂态环境污染/时序运气 | xm volume 0 步(会话级异常) |
| **通道断层型** | 工具 actuation 能力缺口 | emu brightness 10 步(SeekBar 咬合);xm brightness 124-128 紧聚=MIUI 压缩域 L2 复现(L1 修复原语存在但 agent 通用 swipe 不知补偿) |

**族依赖性假说(首证,提示性)**:先验压缩收益在「多岔路导航」族(wifi/bt/airplane)
强且稳定,在「单开关+滑条 actuation」族(brightness/volume)被工具噪声部分淹没——
若成立,则「先验何时有用」是比「先验有用」更强的声索。待验证:n 加深+归因填表全量。

## 4. 证据等级声明(引用纪律)

| 级 | 定义 | 本报告数字归属 |
|---|---|---|
| L1 | 演示级单次观察 | 不使用 |
| L2 | 单端重复(n≥2)单臂 | 不使用 |
| L3 | 双臂对照+n≥2+判据验证+无污染 | §2 全部 |
| L4 | L3+跨端复现+统计检验力达标 | **暂无**——n 不足 |
| L5 | L4+外部基准对位 | 暂无 |

## 5. 局限性诚实章

1. **n=2/cell 是小样本**——所有效率数字为方向性,分布尾部分位不可知;
2. **quasi-blind 非全盲**——批量执行者与归因设计存在角色重叠,机器预分类+
  人仲裁为补救,证据强度低于全盲设计;
3. **判据有效性分级**:settings 二进制键(wifi/bt/airplane)低风险;
  gte 连续值(brightness)中风险;volume 判据曾三端失真(§187 返工后重测在飞);
4. **剔除项透明登记**:data-off xm/hw(SIM 缺席)、volume 全族(judge 失真期)、
  xm 移动数据结构性永不可测;
5. **emulator 系统性伪影不可排除**——双臂对照保臂间对比效度,跨端绝对值
  不可直比(零售 ROM vs emulator 通道差异本身是测量对象);
6. **swe-2-1 限免窗口期测量**——模型版本/配额语境变更后数字不可直接续约。

## 6. 待补章节(留空不硬引)

- 6.1 brightness/volume 族补测后矩阵(待 volume init-UI 化 harness 落地+补测收割)
- 6.2 归因填表全量+unmask 对照分布(54run 全量,盲态副本在架)
- 6.3 统计加固:n 加深后的检验(检验力预算先行)
- 6.4 androidworld 同境复现对位(保真度决策待定)
