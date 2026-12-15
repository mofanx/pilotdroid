# xm agent 死亡根因 forensic(2026-12-15 t2,纯只读)

## 判词(6.5条款有界阴性):排除五类机制后无直接证据归因——best-fit候选=MIUI PowerKeeper shell daemon清扫,但零直接证据不得下死刑;kernel OOM因dmesg权限被拒不可排除

死亡事实本身铁证:原pid消失,复活后pid8031(PPID=1,setsid detach正常),当前ps唯一app_process。
死亡窗:bench结束~15:10 → d2首测17:08之间(agent.log mtime 15:01:58只是最后活动非死亡时刻——idle agent不写日志,窗不可由此收窄)。

## 排除清单(阴性证必附,§6.5义务)

| # | 机制 | 排除证据 | 强度 |
|---|---|---|---|
| 1 | AMS adj-based kill(am_kill) | events buffer覆盖12-13至今,死亡窗内am_kill仅4条全部com.android.settings,零uid2000/app_process;机制注:shell daemon非AMS追踪对象,此类kill本不适用 | 强 |
| 2 | lmkd内存清扫 | 全天logcat lmkd计数=0;11GB内存测试机,全天low.memory/memory.pressure关键词=0,当前MemAvailable 5.6/11.4GB | 中( caveat:MIUI上lmkd kill是否必log未证,阴性效力打折) |
| 3 | native crash(SIGSEGV/ABRT) | 死亡窗zero Fatal signal/DEBUG行;crash buffer零记录;t1解剖时原agent.log零crash/exception | 强 |
| 4 | java exception致死 | 同上③——JVM未捕获异常必打印stderr→agent.log,原log零异常 | 强 |
| 5 | 自杀(idle-exit设计) | Agent.java无idle-exit路径:main thread Looper.loop()永恒,System.exit仅存在于显式AGENT_STOP(0x00F0)op两处;facade/serve/bench均无自动stop调用链(grep全仓) | 强 |
| 6 | adb session死亡传播 | setsid+nohup detach实证(现agent PPID=1);n1-n3三夜agent存活整夜反证 | 强 |

## 不可排除(如实登记)

1. **kernel oom_killer**——`dmesg: klogctl: Permission denied`(selinux),内核日志不可达=此路径证伪不能。
   可行性低但非零:11GB轻载测试机,但死亡窗内存状态不可重建;
2. **MIUI PowerKeeper shell-daemon清扫(best-fit候选)**——支持:PowerKeeper在死亡窗每~5min活跃
   (alarm 15:02/15:07/15:09/15:17),FrozenApp子系统全天26hits;MIUI对后台进程清扫激进有文献级口碑;
   shell daemon被杀不产生AMS日志(非追踪对象)与零痕迹观测一致。反对:无任何uid2000相关kill行,
   且n1-n3三夜同环境存活数小时——若清扫存在为何三夜不发作?**这一反问使best-fit也存疑**;
3. **AGENT_STOP被某client发出**——原agent.log(唯一可能留session痕迹处)被梯子复活时的`>`重定向覆写,
   证据灭失不可重建(教训:复活前应先cp原log——已登记仪器纪律)。

## 对今夜n5的风险含义(操作层交付)

**若今夜agent再死,可见/不可见边界(与d2时代的本质变化)**:
- ✅**可见**:t1修复后每次重断言失败产出`REASSERT-FAIL oracle=ON press=PRESS-ERR:ConnectionRefusedError`显眼行
  +REASSERT-RETRY终态——死亡不再隐形,且首次FAIL时刻即死亡时间上界;
- ✅**可见**:全夜REASSERT-OK=每个keeper样本自带「仪器活着且按压到位」自证——阴性即阳性证据;
- ⚠️**仍不可见**:死亡根因本身(logcat在夜间仍无干预,死亡时刻窗只能靠首条FAIL收窄);
- ⚠️**注意**:reassert仅在噪声/轮尾触发——若agent死于两轮中间且再无噪声,死亡可能整段不显影,
  但轮尾重断言每轮必发(16次/夜)=最坏显影延迟一个轮间隔(~25min),不再是d2的整批8发空转。

**明早收割第一刀顺序(预冻结)**:
1. grep REASSERT-FAIL夜日志——有则先查agent生死再归因keeper(本条今晨已立,今晚生效);
2. `adb -s ba0d072d shell ps -A | grep app_process`pid与8031比对——pid变化=死亡实锤且可界窗;
3. agent.log mtime+行数——复活覆写后的新log若存在session ended异常行给出死亡方式线索;
4. 若实锤死亡且REASSERT-FAIL行连接 refused——按本报告候选清单复查,勿直接归因keeper机制。

## 附带方法论登记
- logcat buffer在xm上覆盖约19h+(00:52→19:39实测)——死亡窗forensic窗口约半天,夜间死亡明早取证**仍在buffer内**,收割时应立即grep加固证据链;
- events buffer覆盖2天+——am_kill类取证窗更宽;
- **复活前必cp原agent.log**——本次覆写灭失是仪器纪律缺口,建议入night-ops或deploy脚本注释。
