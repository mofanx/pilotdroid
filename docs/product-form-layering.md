# 产品形态分层立法 v1(2026-12-07,ms_d41d0b63-t1)

## 一、两层形态明牌
pilotdroid后台自动化分两层,**不许含糊混写**:

| | autonomous(自主层,产品灵魂) | tethered(系留层,能力增强) |
|---|---|---|
| 定义 | 伴生app+shell级dex探针,设备端自足 | scrcpy等VD镜像,host常连adb |
| 关屏能力 | **panel-off径已通**(SpikePower实证:Awake+284树+注入活) | 同能力但需host |
| 部署 | 设备一次授权,脱离host可跑 | host进程存活依赖 |
| 依赖 | 零第三方(spw.jar 1.6KB自研dex) | scrcpy第三方(可选外挂不入核) |
| 场景 | 卧室/移动全场景 | 床头host常开增强 |

**立法**:README/文档凡述能力必标层名;autonomous层为默认承诺,
tethered层只作可选增强,不得以tethered能力冒充autonomous证据。
scrcpy定位:**机制参考+fallback备案,依赖零引入**(§280实证已复刻其核心机制)。

## 二、状态名词操作化立法(防第六次同族病,入测量闸)
**教训谱系**:「关屏」一词五次歧义灾(POWER键Sleep/锁屏keyguard/panel-off/
scrcpy-turn-off/超时灭屏)——每个词必须附实测坐标,否则测量/产品文档皆不可引。

凡文档/实验/判决出现屏幕状态词,必须附二元组 **[方法×实测值]**:
- **方法**:POWER键/SpikePower power-off/超时/scrcpy/其他(写名)
- **实测值**:`mWakefulness=`(Awake/Asleep/Dozing) + gprobe树nodes数 + 注入活性(活/死)
- 操作化对照表(hw实证基线,2026-12-07):

| 状态词(禁单独使用) | 方法 | mWakefulness | 树nodes | 注入 |
|---|---|---|---|---|
| panel-off | SpikePower mode=0 | **Awake** | **284完整** | **活** |
| powerkey-off | KEYCODE_SLEEP | Asleep/Dozing | 36锁屏层 | 无靶 |
| lit-awake | 常态 | Awake | 284 | 活 |

**闸门**:文档/实验缺二元组=review拒收,与judge标定同级。
## 三、存量措辞审计结论
audit范围:README+docs/scan——「关屏不锁屏」纪律条款(AGENTS.md§214)表述
「关屏(Dozing/Asleep)」按新立法实为powerkey-off族;纪律本意=卧室无光,
**panel-off径比原纪律更优**(Awake保活+零光),纪律条款建议下一波修订措辞
(本波仅登记不擅改纪律文本)。
