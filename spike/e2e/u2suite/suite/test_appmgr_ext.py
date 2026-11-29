# coding: utf-8
#
# PILOTDROID EXTENSION — not upstream uiautomator2 mobile_tests.
# Pins for the W1 u2-alignment additions (§57-B P1):
#   app_install/app_uninstall/app_clear round-trip + swipe_points smoke.
# The semantic heart of swipe_points (arc-length interpolation, V-shape
# apex passage, degenerate rejection) is pinned in Rust unit tests
# (client.rs polyline_tests); this file is the end-to-end wire smoke.

import os
import re
import threading
import time

import pytest
import uiautomator2 as u2

FIXTURE_PKG = "io.appium.android.apis"
APK_CACHE = os.path.expanduser(
    os.environ.get("APIDEMOS_APK",
                   "~/.cache/pilotdroid/fixture/ApiDemos-debug.apk"))


def _miui_install_gate_confirmer(d: u2.Device, stop: threading.Event):
    """MIUI-family AdbInstallActivity auto-confirm — races the 10s
    auto-deny countdown, taps 「继续安装」 when it appears (same race as
    fixture-doctor.sh, but coordinates resolved live from the a11y
    dump, NOT hardcoded — the hardcoded (414,3599) in fixture-doctor
    missed by ~680px on the current layout, see ledger)."""
    while not stop.is_set():
        try:
            xml = d.dump_hierarchy()
        except Exception:
            time.sleep(0.8)
            continue
        m = re.search(r'text="继续安装"[^>]*bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', xml)
        if not m:
            m = re.search(r'bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"[^>]*text="继续安装"', xml)
        if m:
            x = (int(m.group(1)) + int(m.group(3))) // 2
            y = (int(m.group(2)) + int(m.group(4))) // 2
            d.click(x, y)
            return
        time.sleep(0.8)


def test_app_mgmt_roundtrip(d: u2.Device):
    """uninstall → gone; install → back; clear → Success. Ends with the
    fixture RESTORED (the suite's other tests depend on it)."""
    if not os.path.isfile(APK_CACHE):
        pytest.skip(f"ApiDemos apk not cached at {APK_CACHE} — "
                    "run fixture-doctor.sh first")
    assert d.app_clear(FIXTURE_PKG) is True
    assert d.app_uninstall(FIXTURE_PKG) is True
    out = d.shell(f"pm path {FIXTURE_PKG}").output
    assert "package:" not in out, "fixture must be gone after uninstall"
    stop = threading.Event()
    t = threading.Thread(target=_miui_install_gate_confirmer,
                         args=(d, stop), daemon=True)
    t.start()
    try:
        d.app_install(APK_CACHE, bypass_low_target_sdk=True)
    finally:
        stop.set()
    out = d.shell(f"pm path {FIXTURE_PKG}").output
    assert "package:" in out, "fixture must be back after install"
    # A reinstalled fixture is PRISTINE — the one-shot MIUI LBE
    # ReviewPermissions page re-arms and would hijack the next
    # app_start (foreground becomes com.lbe.security.miui), cascading
    # into every fixture-dependent test downstream. Flush it exactly
    # like fixture-doctor does: launch once, tap 「确定」 if present.
    # NOTE: app_clear is deliberately NOT re-run after this — clearing
    # would re-arm the LBE page again (hard-learned ordering).
    d.shell(f"monkey -p {FIXTURE_PKG} -c android.intent.category.LAUNCHER 1")
    time.sleep(2.5)
    xml = d.dump_hierarchy()
    m = re.search(r'text="(?:确定|允许|同意|OK|Allow)"[^>]*bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', xml)
    if not m:
        m = re.search(r'bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"[^>]*text="(?:确定|允许|同意|OK|Allow)"', xml)
    if m:
        x = (int(m.group(1)) + int(m.group(3))) // 2
        y = (int(m.group(2)) + int(m.group(4))) // 2
        d.click(x, y)
        time.sleep(1.0)
    d.press("back")
    time.sleep(0.5)


def test_swipe_points_wire_smoke(d: u2.Device):
    """3-point polyline injects without error and returns ok; the
    degenerate inputs are rejected host-side (ValueError, no inject)."""
    w, h = d.window_size()
    cx = w // 2
    ok = d.swipe_points([(cx, int(h * 0.8)), (cx, int(h * 0.5)),
                         (cx, int(h * 0.75))], duration=0.6)
    assert ok is True
    with pytest.raises(ValueError):
        d.swipe_points([(cx, 100)], duration=0.3)
    with pytest.raises(ValueError):
        d.swipe_points([(cx, 100), (cx, 100)], duration=0.3)
