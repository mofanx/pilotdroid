# 重启恢复链实证解剖报告(t2 lane,2026-12-15 午后)

> 任务:M1 验收线「adbd 重启/设备重启自动重部署」悬空至今的实证定界。
> 仪器:`crates/pilotdroid-agent/tests/restart_chain_probe.rs`(env 门控,本报告全部原始 PROBE 行在附录)。
> 测量平面隔离:emulator 实验全部走**私有 adb server(-P 5999)**——该 server 连 xm/hw 都不可见
> (USB 独占),kill-server 只杀私有实例;dash 实验只用 per-device disconnect/connect。
> **xm/hw 零波及实证**:实验前/中/后 `adb forward --list` 三条规则(17933/17934)全程在场,tcpdrop
> 快照行内嵌证据。今夜 n5 矩阵零接触。

## 〇、分层模型(判决映射,先于数据冻结)

| 层 | 灾难 | 死亡半径(先验假设,待实证) |
|---|---|---|
| L0 | host adb server 死亡(kill-server) | forward 规则=server 进程内存态;设备端零波及 |
| L1 | TCP transport 丢失(disconnect) | 仅该设备 transport;设备端进程不受影响 |
| L2 | adbd 设备侧重启(adb root toggle) | transport 断+?agent 进程存亡未知(setsid 理论上应活) |
| L3 | 设备重启 | 设备端一切进程死;jar 持久性未知;forward 宿主侧存续未知 |

## 一、实证矩阵(全部实测,非推断)

### L0 host server 死亡(emulator-5554,私有 server)
```
PROBE|killserver|post_op_deadserver|op=err;kind=Recover(stage=restart;Connection_refused);ms=21
PROBE|killserver|post_snapshot|agent_pid_before=7370;agent_pid_after=7370;forwards_after=(空)
PROBE|killserver|post_op_existing_session|op=ok;ms=10   ← server复活后透明自愈
PROBE|killserver|post_session_generation|generation=1
```
- forward 规则**全灭**(server 内存态)✓先验;
- 设备端 agent **毫发无损**(pid 不变,甚至无感知)——死亡半径严格限于 host;
- server 死亡期间 op 报错链:`Recover(stage=restart; Connection refused)`——语义准确但**暴露一个缺口:
  adb_client crate 永不自动 spawn server**(CLI 的 `adb_transport_or_start_server` 兜底只覆盖新调用,
  存量 session 的恢复梯子没有这一级);
- operator 重启 server 后,**存量 session 下一次 op 透明自愈(10ms,含 forward 重建+HELLO)**——
  connect 路径本身内含 forward 建立,梯子不需要任何额外机制。

### L1 TCP transport 丢失(dash,主 server,per-device disconnect)
```
PROBE|tcpdrop|post_op_disconnected|op=err;kind=Recover(stage=restart;no_device_matching);ms=2
PROBE|tcpdrop|post_snapshot|agent_pid 30812 → 30812(不变);dash的forward灭,xm/hw的幸存
PROBE|tcpdrop|post_op_existing_session|op=err;kind=Timeout;ms=7494  ← 见③
PROBE|tcpdrop|post_fresh_session|establish_ms=9826;op=ok
```
- agent 进程**完全存活**——transport 丢失与进程死亡两个变量干净分离;
- forward 规则是 **transport 作用域**:设备 disconnect 只灭该设备自己的规则,他机不受影响(与 L0 的全灭对照);
- 设备缺席期 op 报错 `no_device_matching`——2ms 快速失败,语义准确;
- **③重要异常**:重连后存量 session 第一发 op 走了梯子(generation=1),梯子**重启了 agent**
  (pid 30812→25831)且重放 op **Timeout(7.5s)**。stage-1 connect 本应直连成功(agent 活着),
  实际却落到 restart——n=1 未归因,候选:旧 conn 顶替竞态/TCP 高延迟链路下 HELLO 超时阈值过紧。
  新鲜 session 建立耗时 9.8s(对照 emulator 上 5ms)——**TCP 高延迟链路恢复成本百倍于本地**。

### L2 adbd 设备侧重启(emulator,adb root)
```
PROBE|adbdrestart|post_snapshot|agent_pid 7370 → none   ← ★agent死了
PROBE|adbdrestart|post_op_existing_session|op=ok;ms=926  ← 梯子926ms透明复活
PROBE|adbdrestart|final|agent_pid_final=7506(新pid)
```
- **核心否定实证:`nohup setsid` 不足以让 agent 在 adbd 重启下存活**——先验(注释里"survives shell exit")
  只对 shell 退出成立,对 adbd 重启不成立。机制未归因(候选:init 停服务时杀进程组/cgroup 清扫;
  与 transport 无关——L1 已证 transport 丢失不死);按 6.5 条款此机制判定为「单路径阴性+候选清单」;
- forward 规则灭(与 transport 断开一致);
- **梯子表现最佳的一层**:926ms 完成「检测死 conn→restart 重装启动→HELLO→重放 op」全链,
  对调用方完全透明——watchdog 设计在这一层正确履职。

### L3 设备重启(emulator,shell reboot;两轮实测)
```
第一轮:boot_walltime=52s;jar存续✓(28876B);agent死✓;forward灭✓
PROBE|reboot|post_op_existing_session|op=err;kind=Recover(stage=retry;...failed_to_fill_whole_buffer)
第二轮(窗宽标定,boot_completed轮询+每4s一发exists):
T+29s boot_completed=1 → exists FAIL(同EOF)
T+34s exists SUCCESS ★
```
- jar `/data/local/tmp/pilotdroid/agent.jar` **持久**——重装不需要重 push,梯子 stage-2 restart 就够;
- **恢复是 lazy/caller-driven**:没有任何机制在 boot 后主动拉起 agent——首个 op 触发梯子,梯子完成一切。
  对 daemon 产品语义:恢复层级=「下一次调用时自愈」,不是「boot 后自动就绪」;
- **★boot 就绪窗陷阱(本报告最重要发现)**:boot_completed=1 后 **~5s 内**op 必败,
  错误形态是**误导性 EOF**(`failed to fill whole buffer`——实为 localabstract 尚无监听+启动竞态),
  且 RECOVER_SETTLE=800ms 在 boot 拥塞期**远不够**(app_process 冷启动+dexopt 在 boot 负载下慢一个量级)。
  窗宽实测:boot_completed+29s 败/+34s 通——**窗≈boot_completed 后 5-9s**(n=1,精度如实声明);
- 陷阱的会计后果:任何「设备重启后立刻自动复跑」的编排会撞上此窗并误判为永久失败。

## 二、断点层级定界(总表)

| 层 | agent 进程 | forward 规则 | 梯子自愈 | 恢复耗时实证 |
|---|---|---|---|---|
| L0 kill-server | 存活 | **全灭** | server 复活后透明(缺 auto-spawn 级) | 10ms |
| L1 TCP 断连 | 存活 | 该机灭 | 透明但高延迟链路首 op 可 Timeout(n=1 未归因) | ~10s(高延迟) |
| L2 adbd 重启 | **死亡** | 该机灭 | 全透明最佳 | 926ms |
| L3 设备重启 | 死亡 | 该机灭 | boot 就绪窗外全透明;窗内(~5s)必败 | boot 后 ~34s 总时长 |

**恢复层级终点**:全部四层最终都能恢复到「op 级成功」——M1 验收线的能力**实质上已存在**,
悬空的是实证而非实现;缺口不在「恢复到哪层」而在三处边缘(下节)。

## 三、补全工作量估算(按实证缺口,非想象)

1. **boot 就绪窗重试语义(S 级,~15 行)**:connect_recover 在 EOF 类失败上加一次
   backoff 重试(settle 800ms→3s 递增),窗内失败变延迟成功而非报错——覆盖 L3 唯一真缺口;
2. **存量 session 的 server auto-spawn(S 级,~10 行)**:梯子 restart 阶段的 Adb 错误若含
   Connection refused,先试 `adb start-server` 等价物再重试——对齐 CLI 已有兜底,补齐 L0 最后一里;
3. **tcpdrop 首 op Timeout 归因复测(S 级,半小时)**:n=1 未归因项,需 3 连发复测分辨
   「顶替竞态」vs「HELLO 超时阈值」——若后者,调阈值一行;
4. **proactive boot 拉起(M 级,独立设计)**:若产品语义要「boot 后零调用即就绪」,
   需 host 侧 watcher 进程轮询设备——但按 laziness 原则,**lazy 恢复对 agent 类产品语义已足够**,
   不建议实装除非有真实用户场景。

## 四、ADR-008 战略探针(dash 反射枚举)——含一个任务前提更正

### ★前提更正:dash 不是 stock A17
`ro.product.manufacturer=Xiaomi`、`ro.product.device=dash`、`ro.build.version.incremental=OS4.0.4.0.XPLCNXM`——
**dash 是小米 HyperOS 4(SDK37)**,不是 stock Android。「MIUI 死刑是否平台限定」的正确 stock 参照
实际是 emulator-5554(sdk_gphone64_x86_64=AOSP 镜像)——已补测。

### 反射枚举对照(SurfaceControl,ProbeClasses 同一探针)
| 方法族 | xm(MIUI V816/API34,ADR-008 在案) | dash(HyperOS4/SDK37) | emulator(stock/SDK33) |
|---|---|---|---|
| captureDisplay/captureLayers 族 | 剥离 | **剥离**(grep 零命中) | **全部存活**(6 方法含 native 实现) |
| getPhysicalDisplayToken/Ids | 剥离 | **剥离** | **存活**(public static) |

### 判词
1. **抓帧方法剥离是小米 OEM 政策,非 Android 平台行为**——stock AOSP 反射面完整;
2. **剥离政策跨代稳定**:MIUI V816(API34)→HyperOS 4(SDK37)两代一脉,指望小米未来松绑不现实;
3. ADR-008 的「AOSP/Pixel 类 ROM 上 VD 镜像(scrcpy 同构)预计 30-60fps 仍未实测」——**反射级前置条件
   实证在场**;剩余未知是 shell 权限够不够调通(emulator 宽松环境不具代表性, Pixel 类真机缺样本);
4. 边界如实声明:emulator 只能证「方法存在」,不能证「权限策略放行」——stock 零售真机(Pixel)
   的端到端 verdict 需要真机样本,当前矩阵无此设备。

## 五、附:原始证据(关键 PROBE 行全保留)

场景驱动命令:
```
PD_PROBE_SERIAL=emulator-5554 PD_PROBE_SCENARIO=<killserver|adbdrestart|reboot> PD_ADB_PORT=5999 \
  cargo test -p pilotdroid-agent --test restart_chain_probe -- --nocapture
PD_PROBE_SERIAL=11.0.0.2:5555 PD_PROBE_SCENARIO=tcpdrop PD_ADB_PORT=5037 (同上)
```
完整 PROBE 行见 ledger §358+ / 本文件 git 版本对应实验批次;私有 server 5999 实验后已 kill 清场。
emulator/dash 终态:agent 均活体运行(fresh pid),forward 规则按需重建,零残留实验态。

## 六、反例与偏差登记(诚实声明)

1. boot 窗宽 n=1(5-9s 区间),不同机型/boot 负载下会漂移——判词用区间不用点值;
2. tcpdrop Timeout 未归因(n=1),已列入补全第 3 项,不得引用为「TCP 链路必超时」;
3. adbd 重启杀 agent 的**机制**未归因(init cgroup 清扫为候选非实证)——事实层级判决不受影响;
4. dash 反射枚举首轮输出被连接抖动截断,最终判词基于重连后的完整输出;
5. emulator 实验在私有 server 平面进行,与生产 5037 平面协议同构但非同一进程实例——
   外推到生产 server 的唯一差异是「kill-server 时 xm/hw forward 会真死」,本报告 L0 结论已按此折算。
