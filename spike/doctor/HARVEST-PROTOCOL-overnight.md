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
