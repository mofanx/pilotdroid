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
    subprocess.run(["adb","-s",serial,"shell","input","keyevent","KEYCODE_MEDIA_PLAY"],capture_output=True,timeout=8)
    time.sleep(0.8)

def _playback_stop(serial):
    subprocess.run(["adb","-s",serial,"shell","input","keyevent","KEYCODE_MEDIA_STOP"],capture_output=True,timeout=8)
    subprocess.run(["adb","-s",serial,"shell","input","keyevent","KEYCODE_HOME"],capture_output=True,timeout=8)

def adjust_to(serial, target_mv, max_presses=25):
    """播放态键控调至目标streamVolume绝对值,返回(最终mv,压数)——压底/复原共用"""
    mv, mx = read(serial)
    if mv == target_mv:
        return mv, 0  # 补款(n2夜):已在目标值=跳过播放仪式整个,真零接触
    _playback_start(serial)
    presses = 0
    while mv is not None and mv != target_mv and presses < max_presses:
        key = "KEYCODE_VOLUME_DOWN" if mv > target_mv else "KEYCODE_VOLUME_UP"
        subprocess.run(["adb","-s",serial,"shell","input","keyevent",key],capture_output=True,timeout=8)
        presses += 1; time.sleep(0.4)
        mv, mx = read(serial)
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
