#!/usr/bin/env bash
# discipline.sh — 测试纪律共享原语(用户指令建制化 2026-12-05):
#   ①关屏不锁屏:测试机常在卧室,屏幕常亮既扰眠也无必要——VD路线下物理屏关闭后
#     VD内UI照渲染照命中(xm实证§214),故VD-scoped测试推荐关屏跑;
#     主屏测试先天需亮屏,仅享wake_unlock前置(防keyguard污染)。
#   ②静音纪律见l2runner._silence_gate(python侧,含夜间降额逻辑)。
# 端差异实测(§214):xm POWER键→Dozing;hw POWER键→Asleep;emulator POWER键不吃→KEYCODE_SLEEP兜底。
# 用法: source discipline.sh; disc_wake_unlock <serial>; disc_screen_off <serial>

disc_wakefulness() {  # 读wakefulness态: Awake/Dozing/Asleep
  adb -s "$1" shell "dumpsys power 2>/dev/null | grep -oE 'mWakefulness=[A-Za-z]+'" 2>/dev/null | tr -d '\r' | head -1 | cut -d= -f2
}

disc_wake_unlock() {  # 唤醒+解keyguard(无安全锁设备上等价解锁;有PIN/图案则仅亮屏,测试仍受阻须人解)
  local S="$1" w
  adb -s "$S" shell "input keyevent KEYCODE_WAKEUP" >/dev/null 2>&1
  sleep 0.8
  adb -s "$S" shell "wm dismiss-keyguard" >/dev/null 2>&1
  sleep 0.8
  w=$(disc_wakefulness "$S")
  if [ "$w" != "Awake" ]; then
    echo "DISCIPLINE-WARN[$S] wake_unlock后wakefulness=$w(非Awake)" >&2; return 1
  fi
  return 0
}

disc_screen_off() {  # 关屏不锁屏(VD-scoped测试前置):POWER不吃则SLEEP兜底(emulator)
  local S="$1" w
  w=$(disc_wakefulness "$S")
  [ "$w" != "Awake" ] && return 0  # 已关
  adb -s "$S" shell "input keyevent 26" >/dev/null 2>&1   # KEYCODE_POWER
  sleep 1.5
  w=$(disc_wakefulness "$S")
  if [ "$w" = "Awake" ]; then
    adb -s "$S" shell "input keyevent KEYCODE_SLEEP" >/dev/null 2>&1  # 223,emulator有效
    sleep 1.5
    w=$(disc_wakefulness "$S")
  fi
  if [ "$w" = "Awake" ]; then
    echo "DISCIPLINE-WARN[$S] screen_off失败:POWER/SLEEP双径后仍Awake" >&2; return 1
  fi
  return 0  # Dozing/Asleep皆算关屏成功;锁否取决于设备有无安全锁(环境属性,不可shell置)
}
