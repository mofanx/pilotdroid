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

def setup_wifi(serial, state):
    sh(serial, "svc", "wifi", "enable" if state == "on" else "disable")
    time.sleep(1.5)

def setup_bt(serial, state):
    sh(serial, "svc", "bluetooth", "enable" if state == "on" else "disable")
    time.sleep(1.5)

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
    {"name": "SystemOpenSettings-selfcheck", "kind": "openapp", "pkg": "com.android.settings",
     "setup": setup_none,
     "validate": lambda s: probe_fg_pkg(s) == "com.android.settings"},
]
# 注:Verify 变体(初态即终态的零动作题)不纳入——零判别度且虚增通过率,
# 与上游 116 计数脱钩在此声明;SystemCopyToClipboard 上游属 system 类但
# pilotdroid 无剪贴板能力(三路证伪在档),作归因样本保留见 runner。
