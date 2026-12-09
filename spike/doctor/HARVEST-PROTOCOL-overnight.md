# 过夜8h实证收割protocol(跑前冻结,2026-12-09,p3/t2)

## 成熟点切片
点火时刻t0记入/tmp/paneloff-overnight.log首行;收割窗口=t0+8h。
**按成熟点切片判决,非执行时刻**——晚摘不损失证据(uptime戳在样本内)。

## panel-off持久性判读规则
1. 每行样本格式:`ts acquired/powerMode wakefulness host_uptime_s`;
2. **持久性曲线**:统计powerMode=Off(或hw mScreenAcquired=0)连续段长度;
   - 全程Off=8h零复活→30min外推**验证通过**(无人值守整夜形态成立);
   - 中途转On→记录翻转时刻t_flip,衰减曲线=t_flip-t0——
     判决分支:①翻转后稳定On=一次性复活事件(查唤醒源);
     ②On/Off振荡=竞态/系统干预,需分段分析;
3. **缺口判读(双分支必先排除读径死亡)**:
   - READFAIL行=adb读径死亡,**不计入设备态判决**——
     若READFAIL前后态一致=设备态无翻转证据,持久性按连续段计;
   - uptime跳变(host重启/休眠)=host仪器断档,现象钟不断——
     断档前后连续段分别计,不合并;
4. 空列(无READFAIL标记的漏网)=仪器bug,该样本作废并登记。

## 任务循环可靠性分布判读
1. spec循环每30min一轮,~16样本;每轮result SUCCESS/FAIL入任务日志;
2. 分布统计:SUCCESS率+FAIL步位分布——
   - FAIL步位集中=该步是可靠性瓶颈(产品改进靶点);
   - FAIL步位随机=环境噪声,与panel-off持久性交叉对质
     (FAIL时刻的powerMode态是否翻转);
3. **双测量交叉**:任务FAIL但powerMode全程Off=panel-off非失败因——
   这是「关屏不碍事」的最强证据;任务SUCCESS率与亮屏基线(历史MVP)
   对比=panel-off对可靠性的影响量化。

## 报告入档
衰减曲线+可靠性分布+双测量交叉结论入报告第11章+ledger;
30min外推判决(验证通过/证伪/部分)一句话头条。

## 【补款v2,2026-12-09 12:15,16:50收割前冻结】

### 措辞闸(统计纪律,违例=review拒收)
1. 任务循环~16样本若零失败:**rule-of-three上界=3/16≈18.8%**——
   唯一合法表述:「16轮零失败(95%置信上界失败率<18.8%)的初步信号」;
   **禁用词**:「可靠」「稳定」「可信」「99%」及任何可靠性率声称;
2. 可靠性定案需跨夜累积设计(nights为批次单元,trial总数累积)——
   claim 99%需~300零失败样本≈19夜,本批次只是第一批;
3. panel-off持久性若8h全绿:合法表述上限=「**静默设备+被维持Awake**
   条件下panel-off持久8h」——生态位限定词一个不能少(见confound声明)。

### confound声明模板(收割报告必须含此节,逐项填写)
```
confound声明(强制):
- mStayOn/充电态: [收割时读 dumpsys power mStayOn= + settings stay_on_while_plugged_in]
- WAKEUP时刻表: [任务循环每30min KEYCODE_WAKEUP——wakefulness被仪器喂养的程度]
- 通知/闹钟刺激: [实验期间有无真实刺激到达——xm为测试机默认无]
- 结论限定: 本测量生态位=静默设备+周期性wake喂养+USB连接,
  「自然doze节律下panel-off持久性」不在本批次证据范围内
```
判别逻辑:mStayOn=true或充电中→候选①成立(USB/充电抑制休眠);
wake循环间隔(30min)<设备自然入doze时延(通常<30min)→候选②无法排除,
两候选可叠加——**恒Awake不作单因归因,如实登记多confound共存**。

### 恒Awake三候选判别程序(收割时机械执行)
1. 读`dumpsys power | grep -iE "mStayOn|mWakefulness="`+`settings get global stay_on_while_plugged_in`;
2. 读`dumpsys power | grep -iE "wakelock|Wake Lock"`前5行查agent/gprobe植入性锁;
3. 对照WAKEUP时刻表(任务log ts列)与样本wakefulness——若全程Awake且
   无熄灭间隙:三候选按证据勾选,结论写入confound声明;
4. **判别结果决定doze实验设计权重**:若候选①为主→拔USB即真实场景;
   若候选②为主→doze实验(无wake臂)是必需对照;若③→agent需审计修锁。
