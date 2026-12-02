# transfer-gap 可行性 spike 裁决(p3,2026-12-02)

> 目标:裁决「开源 agent 真机迁移测量」可行性——emulator 公开基准数字 vs 真机表现的迁移差,系 pilotdroid 差异化声索的核心测量面。
> 结论先行:**附条件 GO**——宿主侧环境可建性已实证;真机直连在 androidworld v1 谱系结构性死路(实证);测量架构须走「M3A 移植 pilotdroid 设备层」路线;emulator 侧基线复现被磁盘水位阻塞(98%,1.1G 余量),为用户授权决策点。

## ① 候选清单——五家族谱完整性(t5 判据过)+三枚补充

| 候选 | 类型 | 公开基准 | 设备层耦合 | 迁移测量价值 | 接线成本 |
|---|---|---|---|---|---|
| **M3A** | LLM 多模态(GPT-4V/Gemini) | AndroidWorld 30.6%(emulator) | **emulator 硬耦合**(android_env v1 EmulatorConfig 结构写死) | ★★★★★ 直接可比 | 中(宿主可建,实证) |
| **UI-TARS** | 端到端 VLM(7B/72B 本地模型) | AndroidWorld 46.6%(自报,第三方复现存疑 issue#143) | 模型服务+桌面端框架,间接 adb | ★★★★ 数字最高但自报口径 | 高(GPU/VRAM 硬门槛,宿主无) |
| **Mobile-Agent-v2** | 多智能体协作(GPT-4o+Qwen-VL) | 自有 Mobile-Eval 谱系(**真机动态评测**,非 emulator) | **adb 原生,官方支持 Android+HarmonyOS≤4** | ★★★★ 双端同构天然材 | 中(双 API 密钥依赖) |
| **AppAgent** | LLM+文档自学 | 自有 10 app 谱系 | adb 原生 | ★★★ | 中 |
| **DroidBot** | 非 LLM UI 遍历 fuzzer | 无任务级基准 | adb 原生 | ★ 出局(t5 预审确认:非 LLM 任务智能体,不构成对位) | 低 |

**完整性说明**:t5 判据五家齐备。**补充三枚**:
1. **Mobile-Agent-v3/GUI-Owl-32B**(2025-08,AndroidWorld 73.3% 现役最高)——32B 本地模型,宿主无 GPU 直接出局,但数字是 SOTA 对位锚点,文献面必须收编;
2. **T3A**(androidworld 内建纯文本变体)——a11y 纯文本路径与我方盲驾谱系最近缘,移植测量成本比 M3A 更低,候选池升级项;
3. **android_env v2**(deepmind 官方重写,AndroidDevice/WebSocket 架构,**官方声明支持真机**)——v1 死路的官方出口,但 androidworld 任务评测层仍钉 v1.2.3,迁移代价未定价。

## ② 环境可建性实测——M3A/androidworld(隔离部署全证)

**隔离口径**:uv 静态二进制+py3.11.18 venv 全落 tmpfs(/tmp,RAM),宿主 pilotdroid 依赖树零接触,磁盘 /home 零消耗(98% 水位约束合规)。

实测时间线与证据:
1. 宿主现实:conda 自身缺损(boltons 缺失,`conda create` 直接炸)——uv 路线绕行实证可用;
2. `uv venv --python 3.11`(python3.11.18)——androidworld 文档要求 3.11+,宿主系统 python3.13 与钉版 numpy==1.26.3 不兼容,版本隔离是硬必要非可选;
3. requirements.txt 忠实钉版安装 **exit 0 全过**(numpy 1.26.3/pandas 2.1.4/matplotlib 3.6.1/opencv/grpcio-tools 1.71.0/protobuf 5.29.5,cp311 轮子齐备);
4. **摩擦#1(实证)**:agents 导入即过,但 env_launcher 链炸 `ImportError: state_pb2`——proto 需 grpc_tools 手工编译(2 个 .proto,rc 0 补齐),文档化步骤但属「不看 issue 不知道」类暗桩;
5. 编译后 env_launcher/android_world_controller 导入全通——**宿主侧环境可建性判定:可建**;
6. **hello-world 决定性实测(阴性证据)**:无 emulator 宿主上调用 `get_controller()`——**静默悬挂无超时无报错**(timeout 70s 强杀,日志零字节)。解剖根因:`get_controller` 内 `simulator=EmulatorConfig(...)` 字面写死,console_port/adb_port=port+1 的 5554/5555 对系 emulator console 专属语义,android_env v1 设备发现只认 `emulator-XXXX` 序列——真机(ba0d072d/CFE6R...)在发现层即不可见,且无失败路径设计;
7. 文献旁证:deepmind 官方 issue#19「We do not officially support running AndroidEnv on real devices」(closed not_planned)——v1 谱系真机支持系官方明示非目标;
8. 宿主无 emulator 二进制(~/Android/Sdk 有 platform-tools 无 emulator 包)——emulator 侧基线复现须先装 SDK emulator+system-image(~1G+),磁盘 98% 水位下被**用户授权决策点**阻塞。

**emulator 耦合度定量**:三层次耦合——(a)设备发现层 emulator-XXXX 序列硬编码;(b)a11y 通道 grpc 8554 forwarder apk 设计为 emulator -grpc 配套(有 uiautomator dump 兜底路径,a11y 层非死穴);(c)任务评测层 116 任务依赖 Pixel6/API33 镜像预装 app 谱系+快照语义+freeze_datetime——**(c) 层才是迁移测量的真成本所在**,任务环境在真机上重建是测量设计的主体工程。

## ③ GO/NO-GO 裁决:**附条件 GO**

测量价值成立(SOTA 对位缺口实证:全部公开数字皆 emulator 域,真机迁移测量属首家空白),宿主可建性已实证,且存在低成本架构路线。条件与阻塞点诚实登记:

**GO 路线——「M3A/T3A 移植 pilotdroid 设备层」双边测量架构**:
- 关键洞察:M3A/T3A 的 agent 本体是**模型无关的胶水**(prompt 构造+a11y/SoM 感知解析+动作空间解码,动作仅 click/type/scroll/navigate/back/home/answer 八族);设备层与 agent 层在 androidworld 源码内本已分离——移植=保 agent 层原封、将设备层换成 pilotdroid(a11y 树/screencap/注入双机已验证);
- **真机侧**:pilotdroid 双机设备层现成,M3A loop 移植工作量估计小(~百行胶水);任务子集选 awdrive 已实跑的 System/Verify 谱系交集(任务环境已在真机重建过一遍,成本已付);
- **emulator 侧**:官方 harness 原封跑基线(复现 30.6% 谱系锚点),需 emulator 安装授权(磁盘阻塞点)+LLM API 密钥(OpenAI/Gemini,成本用户决策);
- **归因口径**:双边同 agent 同任务,差值分解三轴——设备层保真度差(注入/感知时延)/任务环境重建差(app 版本/数据态)/OEM 系统行为差(安全窗/权限链,我方独有解剖资产)——第三轴系 pilotdroid 独占证据面,迁移差不仅是数字更是归因产物;
- **对照设计**:emulator-vs-真机同窗同任务同 seed 域;真机侧双机(小米 MIUI/华为 HarmonyOS)本身就是迁移差的二层分解。

**前置条件(用户决策点)**:(1) 磁盘授权清理(emulator 镜像 ~1G+);(2) LLM API 密钥预算;(3) 若不授权,降级路线=仅真机侧双边(小米 vs 华为)迁移差测量——emulator 锚点数字引用公开值不复现,声索强度降半级但仍成立。

**NO-GO 降级版提纲(若条件不达成备而不用)**:文献综合版《真机迁移差:公开证据综述》——收集各 agent 论文中 emulator/真机混布证据碎片(Mobile-Agent-v2 真机动态评测谱系/UI-TARS 真机 demo 谱系),无自测数字,纯定位文档。

## ④ 红线与合规
- 全程未触产品代码;隔离环境全落 tmpfs 零依赖树污染;宿主两测试设备零写入(连接实验死于发现层前,无任何 adb 写操作发出);
- 磁盘水位实测 98%(1.1G 余)全程未恶化;tmpfs 占用 ~450M 会话结束即蒸发;
- 本文档为唯一新增共享文件,ledger 附段不 commit。
