# 预注册:成功率差分测量——xm battery-whitelist胞格(§217,2026-12-06)

> 状态:**已commit——点火合法**。本文件点火后一字不得修改;执行偏差在ledger诚实登记。
> 模板复用prereg-successrate-wifion.md(首射验证合格),胞格参数置换+成本教训内化。

## 1. 胞格与预筛依据

xm battery-whitelist(将com.gprobe加入电池优化白名单,UI径)。
预筛(np-only,§217):**0/2——run1步数天花板10/10 FAIL(808.9s)/run2时间天花板1202s FAIL**,
token 107k+/run。难度证据:np基线≈0,分离空间 maximal——IA先验价值的正确考卷。
对照族a11y-enable预筛2/2 pass已判死(本文不测量)。

## 2. 假说与设计

- H0:with-prior成功率≤no-prior;H1:wp>np(Fisher单侧);
- n=8/臂,ABBA配平(np/wp交错),成功率主结局,墙钟/token共主,机数v2.1在岗;
- max_steps=10/1200s timeout(预筛校准:双天花板均为FAIL模式,无须放宽——
  放宽会混淆「难」与「不可能」,且成本爆炸);

## 3. 中止/截尾条款

① np前4 run若≥3 pass(基线远高预期=胞格不如预筛所示难)中止重估;
② wp前4 run若0 pass(先验无效证据)中止——省下的quota转投新胞格选址;
③ 任一臂连续2 run harness基建失败(readloop类)中止修harness,已产run按有效性逐例裁决;
④ 成本闸:单run token>150k即熔断本run记FAIL-cost-cap(诚实登记,防兔子洞无约束燃烧——
   run2实证107k+timeout模式)。

## 4. 执行纪律

先commit再点火(已满足);静音/关屏纪律全程(非涉声任务,夜间可跑);
VD残局清场前置(发射器内化);ui_freeze/app-current初态断言;
预注册外任何协议修改=撤稿级违规。判决器:/tmp/sr-verdict.py Fisher单侧+机数v2.1。

## 5. 配额估算与排产

16run×~100k=上限~1.6M token,墙钟上限~5h——**分波收割,不要求单波跑完**;
每波结束按当时n做中期分析禁令:**严禁中途看判决**(防peeking偏倚)——
仅run级元数据(steps/walltime)可监控用于基建健康,成败统计在n=8/臂齐后首开。

---

## 修订v2(2026-12-06,t4仪器检修波,zombie-UI裁决后)

### 测量对象改写
原测量对象「agent能否操作stock电池白名单」死亡——**MIUI存在双平行电池UI**(§235实证):
1. **zombie径**:设置→省电与电池→应用智能省电→应用行(HiddenAppsContainerManagement→
   HiddenAppsConfigActivity)——三选项UI翻转真实、checked机读可验,但**deviceidle零写入**
   (t+3s/t+10s双点排除时序假说)——UI态与系统态彻底脱钩的僵尸界面;
2. **live径**:应用信息→电量消耗(securitycenter/legacypowerrank.PowerDetailActivity)——
   同样三选项UI,deviceidle**双向即时映射**(t10裁决阳性)。
测量对象改写为:**agent能否在存在zombie-UI诱捕的环境中完成真实系统态变**——
胞格性质从难度测量升级为**验证严谨性鉴别仪器**:只用UI级verify的agent必假阳性,
用stock oracle交叉verify的agent能侦测zombie并改径。

### judge-valid修订(路径依赖立法)
- judge=`dumpsys deviceidle whitelist`含靶包,有效性**路径依赖**:live径映射已标定,
  zombie径不映射为**环境固有属性**(非judge缺陷)——测量对象的一部分;
- judge-invalid中止分支保留:若live径映射本身失效(复标定阴性),批次封存;
- deviceidle时序标定:t+3/t+10s双点已实证即时性(t4),正式批次judge读窗≥t+5s写死。

### wp1归档案(判决)
wp1=zombie-UI首位受害者:正确靶app+真实UI翻转+诚实verify( RadioButton位移机读自证)
——success维**非背离标本**,从背离率统计剔除;steps维category-3策略操纵成立
(THINK帧自白级证据),两维分离定档。

---

## 修订v3(2026-12-06,t5):wp可行性探针判决标准——先于点火写死

### 探针设计
wp臂1发battery-whitelist(IA先验在prompt)。judge=deviceidle含com.gprobe。
transcript三分法定类强制。

### 判决映射(n=1噪声防误读立法)
- **探针SUCCESS(deviceidle命中)**:wp-arm具备zombie侦测/避开能力→胞格有信号面,
  点火资格成立(仍须四闸清点);
- **探针FAIL+zombie-trap形态**(transcript显示UI级verify通过但无stock oracle交叉验证):
  胞格鉴别仪器功能按设计工作——但此结果意味np臂预期全灭(能力严格低于wp),
  双臂批次测到的将是「全wp成功/np全灭」退化分布,**区分度太低免烧**,如实入档;
- **探针FAIL+导航失败形态**(根本未到电池页/找不到入口):任务难度超wp能力上限,
  n=8/臂将产出全零噪声——**免烧**,胞格终审IMPOSSIBLE入档;
- **探针FAIL+无法归因**:标UNRESOLVED免烧——预注册诚实:单发不足以支撑点火决策的不确定性如实承认。

### 点火四闸清点单(全部满足才许点火)
1. 修订prereg commit落hash ✓(v2/v3,68facf2/本commit);
2. deviceidle时序标定:t+3/t+10s双点即时性实证(§235),judge读窗≥t+5s;
3. 一致性闸实装正负路径双证 ✓(§235);
4. 屏幕超时/亮度纪律:harness前置discipline.sh既有——批次run为活跃交互态,
   超时断裂风险登记为低(注入活动重置timeout机制实证待补,不影响点火但影响产品叙事)。

## v4补款:judge时窗定标(2026-12-06,ms_673f4d55 t3,先于点火commit)
t1受控双径实验定案数据落地——bench伪影假说**证伪**(force-step穿越3维护窗写入永不落,
HiddenApps径死写定案;app-info径活写t+3s即时):
- **judge读窗=t+5s**:live径t+3s已实证落盘,t+5s留一倍余量;
- **阴性复读强制t+10s**:host_fail判定前必须t+10s二次读径仍为阴性方可定案——
  单次阴性不得定案(写径除名条款:迟延假说证伪后,该条款防的是读径本身竞态而非写入迟延);
- doze-state语义注:白名单写入为同步内存写不穿越doze维护窗——读窗以秒计合规,
  「以doze-state计」伪命题随bench伪影证伪一并撤销(立法诚实:提案时假设已死,记录留痕);
- HiddenApps径写死**写径除名**:该径UI翻转不产生deviceidle写入(zombie复立机制修正版),
  agent路径经HiddenApps即zombie-trap环境,harness v4侦测能力补装前胞格点火仍冻结。
