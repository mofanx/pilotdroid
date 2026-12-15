#!/usr/bin/env python3
"""volctl — 音量控制助手脚本(spike-only,ponytail:复用l2runner战役级读径+压底链模式)
用法: volctl.py read <serial>           → 输出 "MV/MX ratio%"
      volctl.py floor <serial>          → 静默wav播放态压底至ratio<=0.15(幂等)
      volctl.py restore <serial> <mv>   → 写回原音量绝对值(同播放态键控径,向上)
纪律依据:l2runner §203/§214/§217——settings键级写入与物理轨脱钩,唯一可信径=
媒体播放态下音量键(播放态键控MUSIC)。"""
import subprocess, sys, os, re, time, wave

def read(serial):
    r = subprocess.run(["adb","-s",serial,"shell","dumpsys","audio"],capture_output=True,text=True,timeout=15)
    msec = re.search(r"STREAM_MUSIC:(.*?)(?:\n\s*- STREAM_|$)", r.stdout, re.S)
    if not msec: return None, None
    sec = msec.group(1)
    mx = re.search(r"Max: (\d+)", sec); sv = re.search(r"streamVolume:(\d+)", sec)
    if not (mx and sv): return None, None
    return int(sv.group(1)), int(mx.group(1))


def _keyevent(serial, key, timeout=8):
    """input keyevent带冻结免疫——深doze态input二进制无限阻塞(2026-12-15 t5复核实证:
    xm plugged+stayOn=15仍入Dozing,音量键WAIT_FOR_RESULT永远等不到dispatch=悬挂,
    host超时强杀后device侧遗留orphan app_process)。超时按零位移处理继续收敛循环,
    由max_presses兜底防死循环——正常路径语义零变化。"""
    try:
        subprocess.run(["adb","-s",serial,"shell","input","keyevent",key],capture_output=True,timeout=timeout)
        return True
    except subprocess.TimeoutExpired:
        return False

def _playback_start(serial):
    wavcache = "/tmp/disc_silence.wav"
    if not os.path.exists(wavcache):
        with wave.open(wavcache,"wb") as w:
            w.setnchannels(1); w.setsampwidth(2); w.setframerate(8000)
            w.writeframes(b"\x00\x00"*8000*20)
    subprocess.run(["adb","-s",serial,"shell","mkdir","-p","/sdcard/.pilotdroid_disc"],capture_output=True,timeout=8)
    subprocess.run(["adb","-s",serial,"push",wavcache,"/sdcard/.pilotdroid_disc/disc_silence.wav"],capture_output=True,timeout=15)
    subprocess.run(["adb","-s",serial,"shell","am","start","-a","android.intent.action.VIEW",
                    "-d","file:///sdcard/.pilotdroid_disc/disc_silence.wav","-t","audio/wav"],
                   capture_output=True,timeout=10)
    time.sleep(2.5)
    # 补款(n2夜实证):am start复用activity不重播=session空=音量键落空(EMUI上行25压1中根因)
    # ——显式MEDIA_PLAY确保播放态激活;wav本身静默,补播零噪声
    _keyevent(serial, "KEYCODE_MEDIA_PLAY")
    time.sleep(0.8)

def _playback_stop(serial):
    _keyevent(serial, "KEYCODE_MEDIA_STOP")
    _keyevent(serial, "KEYCODE_HOME")

def adjust_to(serial, target_mv, max_presses=30):
    """播放态键控调至目标streamVolume绝对值,返回(最终mv,压数)——压底/复原共用

    xm方言洞修复(§357三解剖):
    ①首发吞噬——MIUI音量面板隐藏时首压仅唤醒面板不调整(屏开屏关同构),
      循环按复读自纠(吞噬压=零位移,不占收敛预算);
    ②网格步进——xm键步进=10/150(16档网格),非网格值物理不可达;
      目标值按实测步进snap到最近网格点,精确匹配才不会振荡
      (§340"25压0注册"根因:22等非网格目标使!=循环在两侧网格点间振荡,净位移为零);
    ③循环检测兜底——步进测量异常时防滑档振荡。hw步进=1全整数可达,同码兼容。"""
    mv, mx = read(serial)
    if mv is None or mv == target_mv:
        return mv, 0  # 补款(n2夜):已在目标值=跳过播放仪式整个,真零接触
    _playback_start(serial)
    presses = 0; step = None; seen = []
    while mv is not None and mv != target_mv and presses < max_presses:
        key = "KEYCODE_VOLUME_DOWN" if mv > target_mv else "KEYCODE_VOLUME_UP"
        _keyevent(serial, key)
        presses += 1; time.sleep(0.5)
        new_mv, mx2 = read(serial)
        if mx2: mx = mx2
        if new_mv == mv:
            continue  # 首发吞噬/键被吃掉——零位移不占收敛,但占presses防死循环
        if step is None and new_mv is not None and mv is not None:
            step = abs(new_mv - mv)
            if step > 0 and target_mv % step != 0:
                snapped = round(target_mv / step) * step
                target_mv = max(0, min(snapped, mx if mx else snapped))  # 网格snap:非网格目标物理不可达
        mv = new_mv
        seen.append(mv)
        if len(seen) > 6 and len(set(seen[-4:])) <= 2:
            break  # 循环检测:后4读仅2值=振荡,断
    _playback_stop(serial)
    return mv, presses

if __name__ == "__main__":
    cmd, serial = sys.argv[1], sys.argv[2]
    if cmd == "read":
        mv, mx = read(serial)
        print(f"{mv}/{mx}" if mv is not None else "NA/NA")
    elif cmd == "floor":
        mv, mx = read(serial)
        target = max(1, int((mx or 15) * 0.15))
        if mv is not None and mv <= target:
            print(f"floor: {mv}/{mx}已在闸下 presses=0")  # 语义补款:floor=压底非精确调平,已在下=无操作
        else:
            final, p = adjust_to(serial, target)
            print(f"floor: {mv}/{mx}→{final} presses={p}")
    elif cmd == "restore":
        final, p = adjust_to(serial, int(sys.argv[3]))
        print(f"restore: →{final} presses={p}")
