# 虚拟屏可行性 spike 报告(t5复核补齐版,2026-06-04)

## 结论:conditional-NO-GO(catch-22结构性,非技术死刑)

### 实证矩阵
| 环节 | emulator(API33) | 小米(MIUI) | 华为(EMUI) |
|---|---|---|---|
| 建屏 flags=9(own-content) | ✅ displayId注册实体 | 未测 | **未测(普查欠账)** |
| 建屏 flags=1(public可host) | ❌ SecurityException capture权限 | ❌ native abort(No pending exception族) | 未测 |
| `input -d`定向注入 | ✅ rc=0(原生命令) | — | — |
| `screencap -d`定向截图 | ✅ rc=0但空(无渲染源非路径坏) | — | — |
| app安置(--display) | ❌ settings仍落display0 | — | — |

### 管制差异首发证据(形态学)
同dex同flags——emulator报java层SecurityException(可诊断可编程防御),
小米直接ART native abort(不可catch,崩溃级)——**OEM enforce形态本身分叉,
防御设计须分形态:java层可探测,native abort须预探针规避(无法运行时恢复)**

### FLAG_SECURE边界(登记,未实测)
- 预期:FLAG_SECURE窗在虚拟屏上**同样黑屏/拒渲**(WindowManager在合成层过滤,
  与屏类型无关)——spike推断非实证;实测设计:emulator VD上启动银行类demo或
  自造FLAG_SECURE activity,screencap -d观察黑/有
- 含义:虚拟屏不扩大也不缩小SECURE边界,宣传禁语「绕过FLAG_SECURE」
- **优先级低**:SECURE场景本就不是自动化目标面

### 压缩域绕过假说验证设计(华为compress-domain,§152谱系)
**假说**:华为压缩域(显示压缩/合成分流)若作用于默认屏合成管线,
虚拟屏作为独立layerstack可能**不经压缩域**——则VD路径不仅是不打扰用户,
还可能绕过华为压缩域导致的注入/感知失真(L1谱系老敌)。
**验证设计**(三阶段,复用u2suite建制边际成本极低):
1. emulator建钉:VD上跑frozen-v1同形任务(z-order/滑动/截图断言),确立基线diff=0
2. 华为对照:同任务默认屏vs VD双跑——若VD臂失真消失则假说成立,叙事级别重磅
3. 前置条件:华为建屏须先通(当前未测=最大未知)——flags=1 native abort与否决定一切
**成本估算**:若建屏通,一两天;若不通,假说归档待MediaProjection路径

### 逃逸路径三登记(优先级序)
1. **真机capture权限普查**——emulator不授≠真机不授(scrcpy new-display在真机可行为参照)——hw/xm未测是最大的证据空洞,补测成本15min/端
2. **MediaProjection token路径**——用户一次性授权弹窗换永久后台屏,半侵入但合法;
   与「不打扰用户」价值自洽度存疑(授权本身是打扰)
3. **own-content屏+自渲染UI**——控制面自动化(不跑第三方app)场景仍可用,价值收窄

### GO判据自审(诚实)
原判据「shell建屏+定向注入+截图三件套打通即GO」——字面三件在emulator flags=9下可辩称全通,
但**用例级不成立**(own-content屏不能host第三方app=用户价值场景不成立)——
故判conditional-NO-GO:技术可行性与产品价值在flags维度断裂。
若真机普查capture权限实持,可升级GO——普查是第一优先补测。
