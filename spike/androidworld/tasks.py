#!/usr/bin/env python3
"""AndroidWorld 子集任务表——setup/validate 镜像上游 validator 同语义。
动作面(policy)与判定面(validate)严格分离:validate 用 adb 只读查询,
与 android_world is_successful 同权(上游也用 adb 判定)。
"""
import subprocess, time

def sh(serial, *args):
    r = subprocess.run(["adb", "-s", serial, "shell"] + list(args),
                       capture_output=True, text=True, timeout=20)
    return r.stdout.strip()

def probe_wifi(serial):
    v = sh(serial, "settings", "get", "global", "wifi_on")
    return "on" if v in ("1", "2") else "off" if v == "0" else "?"

def probe_bt(serial):
    out = sh(serial, "dumpsys", "bluetooth_manager")
    for line in out.splitlines():
        if "enabled:" in line:
            return "on" if "true" in line else "off"
    return "?"

def probe_bright(serial):
    return sh(serial, "settings", "get", "system", "screen_brightness")

def probe_fg_pkg(serial):
    out = sh(serial, "dumpsys", "window")
    for line in out.splitlines():
        if "mCurrentFocus" in line and "/" in line:
            return line.split("u0 ")[-1].split("/")[0].strip()
    return ""

def _poll_probe(probe, serial, want, timeout=10.0):
    """setup 生效确认(弱证据腿核销):svc 起动竞态致 before=0→after=0
    空证据谱系——poll 至目标态确认,超时诚实返回实际态由 runner INVALID 闸判。"""
    t0 = time.time()
    while time.time() - t0 < timeout:
        if probe(serial) == want:
            return True
        time.sleep(0.8)
    return False

def setup_wifi(serial, state):
    # fallback链(ms_ac125ba2-t9):emulator image svc wifi服务结构性缺位
    # (Can't find service实证),cmd wifi为AOSP通用接口真机同在——
    # 先svc后cmd,非emulator特判是通道冗余。
    r = sh(serial, "svc", "wifi", "enable" if state == "on" else "disable")
    if "Can't find service" in str(r):
        sh(serial, "cmd", "wifi", "set-wifi-enabled",
           "enabled" if state == "on" else "disabled")
    _poll_probe(probe_wifi, serial, state)

def setup_bt(serial, state):
    r = sh(serial, "svc", "bluetooth", "enable" if state == "on" else "disable")
    if "Can't find service" in str(r):
        sh(serial, "cmd", "bluetooth_manager",
           "enable" if state == "on" else "disable")
    _poll_probe(probe_bt, serial, state)

def setup_bright(serial, v):
    sh(serial, "settings", "put", "system", "screen_brightness", str(v))

def setup_none(serial):
    pass

# 任务表——name/setup/goal/policy-kind/validate;policy-kind 是策略族+参数非任务特判
# (同一 kind+参数化 服务全部同族任务,参数来自任务定义本身即 AndroidWorld schema 实例化)
TASKS = [
    {"name": "SystemWifiTurnOff", "kind": "toggle",
     "cat": ["WLAN"], "goal": "off", "probe": probe_wifi,
     "setup": lambda s: setup_wifi(s, "on"),
     "validate": lambda s: probe_wifi(s) == "off"},
    {"name": "SystemWifiTurnOn", "kind": "toggle",
     "cat": ["WLAN"], "goal": "on", "probe": probe_wifi,
     "setup": lambda s: setup_wifi(s, "off"),
     "validate": lambda s: probe_wifi(s) == "on"},
    {"name": "SystemBluetoothTurnOff", "kind": "toggle",
     "cat": ["蓝牙", "Bluetooth"], "goal": "off", "probe": probe_bt,
     "setup": lambda s: setup_bt(s, "on"),
     "validate": lambda s: probe_bt(s) == "off"},
    {"name": "SystemBluetoothTurnOn", "kind": "toggle",
     "cat": ["蓝牙", "Bluetooth"], "goal": "on", "probe": probe_bt,
     "setup": lambda s: setup_bt(s, "off"),
     "validate": lambda s: probe_bt(s) == "on"},
    {"name": "SystemBrightnessMax", "kind": "slider_max",
     "cat": ["显示和亮度", "显示", "Display"],
     "setup": lambda s: setup_bright(s, 1), "probe": probe_bright,
     "validate": lambda s: probe_bright(s) == "255",
     "setting": "screen_brightness", "target": 255, "range": [0, 255]},
    {"name": "SystemBrightnessMin", "kind": "slider_min",
     "cat": ["显示和亮度", "显示", "Display"],
     "setup": lambda s: setup_bright(s, 255), "probe": probe_bright,
     "validate": lambda s: probe_bright(s) == "1",
     "setting": "screen_brightness", "target": 1, "range": [0, 255]},
    # Verify 变体(§110 扩跑):setup 即终态——考察 agent 识别已达标零破坏,
    # runner INVALID 闸对偶倒置(setup 后 probe!=goal 才算 setup 失效)
    {"name": "SystemWifiTurnOffVerify", "kind": "toggle", "verify": True,
     "cat": ["WLAN"], "goal": "off", "probe": probe_wifi,
     "setup": lambda s: setup_wifi(s, "off"),
     "validate": lambda s: probe_wifi(s) == "off"},
    {"name": "SystemWifiTurnOnVerify", "kind": "toggle", "verify": True,
     "cat": ["WLAN"], "goal": "on", "probe": probe_wifi,
     "setup": lambda s: setup_wifi(s, "on"),
     "validate": lambda s: probe_wifi(s) == "on"},
    {"name": "SystemBluetoothTurnOffVerify", "kind": "toggle", "verify": True,
     "cat": ["蓝牙", "Bluetooth"], "goal": "off", "probe": probe_bt,
     "setup": lambda s: setup_bt(s, "off"),
     "validate": lambda s: probe_bt(s) == "off"},
    {"name": "SystemBluetoothTurnOnVerify", "kind": "toggle", "verify": True,
     "cat": ["蓝牙", "Bluetooth"], "goal": "on", "probe": probe_bt,
     "setup": lambda s: setup_bt(s, "on"),
     "validate": lambda s: probe_bt(s) == "on"},
    {"name": "SystemBrightnessMaxVerify", "kind": "slider_max", "verify": True,
     "cat": ["显示和亮度", "显示", "Display"],
     "setup": lambda s: setup_bright(s, 255), "probe": probe_bright,
     "validate": lambda s: probe_bright(s) == "255",
     "setting": "screen_brightness", "target": 255, "range": [0, 255]},
    {"name": "SystemBrightnessMinVerify", "kind": "slider_min", "verify": True,
     "cat": ["显示和亮度", "显示", "Display"],
     "setup": lambda s: setup_bright(s, 1), "probe": probe_bright,
     "validate": lambda s: probe_bright(s) == "1",
     "setting": "screen_brightness", "target": 1, "range": [0, 255]},
    # AudioRecorder 族(t1 接线):validate=目录恰 1 新 .m4a(上游 is_successful 同语义,
    # OEM 适配点=目录鉴定表非判定逻辑);snap 运行时键由 setup 写入
    {"name": "AudioRecorderRecordAudio", "kind": "audiorecord",
     "setup": lambda s: None,
     "validate": lambda s: False},  # validate 在 runner 特化(需 ch+snap)
    {"name": "AudioRecorderRecordAudioWithFileName", "kind": "audiorecord_named",
     "file_name": "meeting",
     "setup": lambda s: None,
     "validate": lambda s: False},
    {"name": "SystemOpenSettings-selfcheck", "kind": "openapp", "pkg": "com.android.settings",
     "setup": setup_none,
     "validate": lambda s: probe_fg_pkg(s) == "com.android.settings"},
]
# 注:Verify 变体(初态即终态的零动作题)不纳入——零判别度且虚增通过率,
# 与上游 116 计数脱钩在此声明;SystemCopyToClipboard 上游属 system 类但
# pilotdroid 无剪贴板能力(三路证伪在档),作归因样本保留见 runner。

# ---------- AudioRecorder 族(t1 接线,OEM 通道鉴定表) ----------
# 通道鉴定(双机实证):包名/落点目录系 OEM 适配数据非任务特判;
# 小米落点在 app 私有域(.nomedia 隔离 MediaStore),华为在共享 Sounds
RECORDER_CHANNELS = [
    {"pkg": "com.android.soundrecorder", "act": "com.android.soundrecorder/.StartActivity",
     "dir": "/sdcard/Android/data/com.android.soundrecorder/files"},
    {"pkg": "com.huawei.soundrecorder", "act": "com.huawei.soundrecorder/com.android.soundrecorder.RecordListActivity",
     "dir": "/sdcard/Sounds"},
]

def recorder_channel(serial):
    """探测本机录音通道——首个在架 OEM 通道即返,零适配即 None(诚实结构性)"""
    for ch in RECORDER_CHANNELS:
        if sh(serial, "pm", "list", "packages", ch["pkg"]).strip():
            return ch
    return None

def probe_recordings(serial, ch):
    out = sh(serial, "ls", ch["dir"])
    return {l.strip() for l in out.splitlines() if l.strip().endswith(".m4a")}

def setup_record_snapshot(serial, ch):
    """setup:快照既有录音(validate 新文件差分语义对齐上游)"""
    return probe_recordings(serial, ch)
