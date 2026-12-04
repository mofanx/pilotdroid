"""M3A × adb-native 设备桥(transfer-gap 测量架构核心件,p3,2026-12-03)

按 docs/transfer-gap-spike.md 测量架构:agent 层(M3A prompt/解析/动作解码)
原封引用 androidworld 源码,设备层换 adb-native 桥——绕开 env_launcher 的
EmulatorConfig 写死层,同一份桥代码可驱动 emulator 与真机(测量对称性即
迁移测量本体)。

桥面契约(duck-typed interface.AsyncEnv 子集,M3A.step 实际消费面):
  logical_screen_size / orientation / physical_frame_boundary
  get_state(wait_to_stabilize) -> State(pixels, ui_elements)
  execute_action(JSONAction) / reset(go_home)
"""
import os
import re
import subprocess
import time
import xml.etree.ElementTree as ET

import numpy as np
from PIL import Image
import io

import sys
sys.path.insert(0, '/tmp/aw-repo')
from android_world.env import representation_utils  # noqa: E402
from android_world.env import json_action  # noqa: E402


def _adb(serial, *args, timeout=90, binary=False):
    cmd = ['adb']
    if serial:
        cmd += ['-s', serial]
    cmd += list(args)
    r = subprocess.run(cmd, capture_output=True, timeout=timeout)
    return (r.stdout if binary else r.stdout.decode('utf-8', 'replace')), r.returncode


class AdbBridgeEnv:
    """adb-native AsyncEnv duck-type。state 真源:screencap+uiautomator dump。"""

    def __init__(self, serial=None):
        self.serial = serial
        out, _ = _adb(serial, 'shell', 'wm', 'size')
        m = re.search(r'(\d+)x(\d+)', out)
        if not m:
            raise RuntimeError(f'wm size unparsable: {out!r}')
        self._w, self._h = int(m.group(1)), int(m.group(2))
        out, _ = _adb(serial, 'shell', 'dumpsys', 'input')
        self._orientation = 0  # hello-world 口径:竖屏契约,旋转变体挂账

    # ---- interface surface -------------------------------------------------
    @property
    def logical_screen_size(self):
        return (self._w, self._h)

    @property
    def orientation(self):
        return self._orientation

    @property
    def physical_frame_boundary(self):
        w, h = self.logical_screen_size
        return (0, 0, w, h)

    @property
    def device_type(self):
        return 'adb-bridge'

    def hide_automation_ui(self):
        pass  # adb-native 桥无 automation overlay——duck no-op

    def reset(self, go_home=False):
        if go_home:
            _adb(self.serial, 'shell', 'input', 'keyevent', '3')
            time.sleep(1.0)

    def controller(self):
        return self

    def get_state(self, wait_to_stabilize=False):
        png, rc = _adb(self.serial, 'exec-out', 'screencap', '-p', binary=True)
        magic = png.find(b'\x89PNG')
        if rc != 0 or magic < 0:
            raise RuntimeError('screencap failed or non-PNG')
        if magic > 0:
            png = png[magic:]  # MIUI [Warning] 前缀污染对齐(§77 谱系)
        img = Image.open(io.BytesIO(png)).convert('RGB')
        pixels = np.asarray(img)
        elements = self._dump_ui_elements()
        self._last_elements = elements
        return _BridgeState(pixels=pixels, forest=None, ui_elements=elements)


    def _pilotdroid_dump(self):
        cli = os.environ.get(
            'PILOTDROID_CLI',
            '/home/yan/.cargo-target/pilotdroid/debug/pilotdroid-cli')
        try:
            r = subprocess.run([cli, '-s', self.serial, 'agent', 'dump'],
                               capture_output=True, text=True, timeout=15)
            if r.returncode == 0 and '<hierarchy' in r.stdout:
                return r.stdout
        except Exception:
            pass
        return None

    def _uiautomator_dump(self):
        _adb(self.serial, 'shell', 'uiautomator', 'dump', '/data/local/tmp/br.xml')
        out, rc = _adb(self.serial, 'shell', 'cat', '/data/local/tmp/br.xml')
        return out if rc == 0 else None

    def _dump_ui_elements(self):
        # 快通道(§149):pilotdroid agent dump 同 schema(uiautomator 兼容XML)
        # 实测 69-94ms vs uiautomator ~60s(emulator)——三个数量级,
        # transfer-gap 墙钟/预算双层数学解锁。TRANSFER_DUMP=uiautomator
        # 回退旧径(对照/排障);agent 未部署设备自动回退。
        if os.environ.get('TRANSFER_DUMP', 'pilotdroid') != 'uiautomator':
            out = self._pilotdroid_dump()
            if out is None:  # agent 不在档——回退旧径不硬死
                out = self._uiautomator_dump()
        else:
            out = self._uiautomator_dump()
        if out is None or '<hierarchy' not in out:
            return []
        try:
            root = ET.fromstring(out[out.index('<hierarchy'):])
        except ET.ParseError:
            return []
        elements = []
        for node in root.iter('node'):
            a = node.attrib
            bm = re.match(r'\[(\d+),(\d+)\]\[(\d+),(\d+)\]', a.get('bounds', ''))
            if not bm:
                continue
            x1, y1, x2, y2 = (int(g) for g in bm.groups())
            truthy = lambda k: a.get(k) == 'true'
            elements.append(representation_utils.UIElement(
                text=a.get('text') or None,
                content_description=a.get('content-desc') or None,
                class_name=a.get('class') or None,
                bbox_pixels=representation_utils.BoundingBox(
                    x_min=x1, y_min=y1, x_max=x2, y_max=y2),
                bbox=representation_utils.BoundingBox(
                    x_min=x1, y_min=y1, x_max=x2, y_max=y2),
                is_checked=truthy('checked'),
                is_checkable=truthy('checkable'),
                is_clickable=truthy('clickable'),
                is_editable=a.get('class', '').endswith('EditText') or None,
                is_enabled=truthy('enabled'),
                is_focused=truthy('focused'),
                is_focusable=truthy('focusable'),
                is_long_clickable=truthy('long-clickable'),
                is_scrollable=truthy('scrollable'),
                is_selected=truthy('selected'),
                is_visible=True,
                package_name=a.get('package') or None,
                resource_id=a.get('resource-id') or None,
            ))
        return elements

    # ---- action execution --------------------------------------------------
    def execute_action(self, action):
        t = action.action_type
        if t in ('status', 'answer'):
            return
        if t == 'navigate_home':
            _adb(self.serial, 'shell', 'input', 'keyevent', '3')
        elif t == 'navigate_back':
            _adb(self.serial, 'shell', 'input', 'keyevent', '4')
        elif t == 'keyboard_enter':
            _adb(self.serial, 'shell', 'input', 'keyevent', '66')
        elif t == 'wait':
            time.sleep(2.0)
        elif t in ('click', 'double_tap', 'long_press'):
            x, y = self._action_xy(action)
            if x is None:
                raise ValueError(f'{t} needs index or x/y')
            if t == 'click':
                _adb(self.serial, 'shell', 'input', 'tap', str(x), str(y))
            elif t == 'double_tap':
                _adb(self.serial, 'shell', 'input', 'tap', str(x), str(y))
                time.sleep(0.1)
                _adb(self.serial, 'shell', 'input', 'tap', str(x), str(y))
            else:  # long_press:adb input 无原语——同点 swipe 1000ms 对齐语义
                _adb(self.serial, 'shell', 'input', 'swipe',
                     str(x), str(y), str(x), str(y), '1000')
        elif t == 'input_text':
            x, y = self._action_xy(action)
            if x is not None:
                _adb(self.serial, 'shell', 'input', 'tap', str(x), str(y))
                time.sleep(0.5)
            text = (action.text or '').replace(' ', '%s').replace("'", '')
            _adb(self.serial, 'shell', 'input', 'text', text)
        elif t == 'scroll':
            cx, cy = self._w // 2, self._h // 2
            dx, dy = {'up': (0, 600), 'down': (0, -600),
                      'left': (500, 0), 'right': (-500, 0)}[action.direction]
            _adb(self.serial, 'shell', 'input', 'swipe',
                 str(cx), str(cy), str(cx + dx), str(cy + dy), '500')
        elif t == 'swipe':
            pass  # 坐标 swipe hello-world 域外,挂账
        elif t == 'open_app':
            raise NotImplementedError('open_app 名称解析挂账——hello-world 域外')
        else:
            raise ValueError(f'unsupported action {t}')

    def _action_xy(self, action):
        if action.x is not None and action.y is not None:
            return int(action.x), int(action.y)
        if action.index is not None:
            els = getattr(self, '_last_elements', [])
            if 0 <= action.index < len(els):
                bb = els[action.index].bbox_pixels
                if bb:
                    return int((bb.x_min + bb.x_max) // 2), int((bb.y_min + bb.y_max) // 2)
        return None, None


class _BridgeState:
    def __init__(self, pixels, forest, ui_elements):
        self.pixels = pixels
        self.forest = forest
        self.ui_elements = ui_elements
        self.auxiliaries = None
