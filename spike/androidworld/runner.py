#!/usr/bin/env python3
"""子集跑批器——全输出落盘取证(t7 纪律)。用法: runner.py <serial> [任务名过滤]"""
import sys, time, json, os, subprocess
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import awdrive, tasks


# 前台劫持谱系(环境级非任务语义,t6/t7 实证):
# permissioncontroller=HarmonyOS 权限审查流多页链;USB 对话框=重协商即弹。
# 分级(t3 红线审查):systemui 族为系统关键径——force-stop 会杀整个
# systemui(状态栏/导航),仅 back/dismiss;permissioncontroller 审查流
# 系残留可安全 force-stop。USB 对话框包名实机未捕获(需物理拔插复现,
# 授权外)——systemui 族按保守覆盖先入册,实机鉴定后精化。
HIJACK_FORCESTOP = {"com.android.permissioncontroller"}
HIJACK_BACK_ONLY = {"com.android.systemui", "com.android.settings"}
HIJACK_PKGS = tuple(HIJACK_FORCESTOP | HIJACK_BACK_ONLY)

def _fg_pkg(serial):
    """前台包探测:mCurrentFocus 优先,PopupWindow 等无 PKG/ACT 形态
    退化 mFocusedApp(残留菜单遮屏实证——PopupWindow:xxx 无包名)"""
    try:
        out = subprocess.run(["adb", "-s", serial, "shell",
                              "dumpsys window | grep -iE 'mCurrentFocus|mFocusedApp'"],
                             capture_output=True, text=True, timeout=8).stdout
        for line in out.splitlines():
            for tok in line.split():
                if "/" in tok and not tok.startswith("u0"):
                    return tok.split("/")[0].strip().rstrip("}")
    except Exception:
        pass
    return ""

def evict_hijackers(serial, rec, phase):
    """通用前台劫持驱散:命中谱系包则 back 有界驱散+留痕——
    setup/validate 同权环境通道(上游执行模型),非动作面绕行;
    界限:仅任务前/后 setup 窗,任务中驱散权归 policy(dismiss_gates)"""
    import subprocess as sp
    evicted = []
    for _ in range(3):
        pkg = _fg_pkg(serial)
        if pkg not in HIJACK_PKGS:
            break
        sp.run(["adb", "-s", serial, "shell", "input keyevent 4"],
               capture_output=True, timeout=5)
        time.sleep(0.8)
        evicted.append(pkg)
    # back 只退一级,谱系包栈底常驻会反复复浮(实证×3轮驱而不散)——
    # 终段 force-stop 清场:环境残留审查流非系统关键径,止污染跨任务渗透
    pkg_end = _fg_pkg(serial)
    if pkg_end in HIJACK_FORCESTOP:  # 分级:仅安全谱系 force-stop
        sp.run(["adb", "-s", serial, "shell", f"am force-stop {pkg_end}"],
               capture_output=True, timeout=5)
        time.sleep(0.6)
        evicted.append(pkg_end + "/force-stop")
    elif pkg_end in HIJACK_BACK_ONLY:
        evicted.append(pkg_end + "/back-only-grade")  # systemui 族禁 force-stop
    if evicted:
        rec.setdefault("evict", []).append({"phase": phase, "pkgs": evicted})
    return evicted

def run_task(serial, t, log):
    named = t.get("kind") == "audiorecord_named"
    g = awdrive.Guardrails(max_steps=18 if named else 12,
                           timeout_s=180 if named else 120)
    sess = awdrive.Session(serial)
    rec = {"task": t["name"], "serial": serial}
    try:
        evict_hijackers(serial, rec, "pre-setup")
        t["setup"](serial)
        time.sleep(1.0)
        evict_hijackers(serial, rec, "post-setup")
        # setup 生效确认——非达标初态是任务前提
        if t["kind"] == "toggle" and not t.get("verify") and t["probe"](serial) == t["goal"]:
            rec.update(result="INVALID", why="setup-ineffective")
            return rec, g
        if t.get("verify") and not t["validate"](serial):
            rec.update(result="INVALID", why="verify-setup-broken")
            return rec, g
        if t["kind"] == "toggle":
            out = awdrive.policy_toggle(sess, g, t["cat"], t["goal"],
                                        lambda: t["probe"](serial))
        elif t["kind"] == "slider_max":
            out = awdrive.policy_slider_max(sess, g, t["cat"], lambda: t["probe"](serial), t.get("range"),
                                            already=lambda: t["validate"](serial))
        elif t["kind"] == "slider_min":
            out = awdrive.policy_slider_min(sess, g, t["cat"], lambda: t["probe"](serial), t.get("range"),
                                            already=lambda: t["validate"](serial))
        elif t["kind"] == "audiorecord":
            ch = tasks.recorder_channel(serial)
            if not ch:
                rec.update(result="DEFER", why="no-oem-recorder-channel")
                return rec, g
            # 快照前置(validate 差分语义:恰 1 新 .m4a,上游同构)
            t["_snap"] = tasks.probe_recordings(serial, ch)
            t["_ch"] = ch
            out = awdrive.policy_record_audio(sess, g, ch["pkg"])
        elif t["kind"] == "audiorecord_named":
            ch = tasks.recorder_channel(serial)
            if not ch:
                rec.update(result="DEFER", why="no-oem-recorder-channel")
                return rec, g
            # fixture 清场(撞名静默拒谱系实证):目标名残档致改名被 app
            # 静默拒绝且链名义完成——上游干净 fixture 精神的连续跑批等价
            import subprocess as _sp
            for f in tasks.probe_recordings(serial, ch):
                if t["file_name"] in f:
                    _sp.run(["adb", "-s", serial, "shell", "rm", "-f",
                             ch["dir"] + "/" + f], capture_output=True, timeout=5)
            t["_snap"] = tasks.probe_recordings(serial, ch)
            t["_ch"] = ch
            out = awdrive.policy_record_audio_named(sess, g, ch["pkg"], t["file_name"])
        elif t["kind"] == "openapp":
            out = awdrive.policy_open_app(sess, g, t["pkg"])
        else:
            out = {"ok": False, "why": "no-policy"}
        time.sleep(1.5)
        if t["kind"] in ("audiorecord", "audiorecord_named") and t.get("_ch"):
            new_files = tasks.probe_recordings(serial, t["_ch"]) - t.get("_snap", set())
            if t["kind"] == "audiorecord_named":
                # 新鲜度口径(vacuous-pass 堵漏实证):<file_name>.m4a 必须在
                # 本跑差分内——残档存在即假绿(meeting.m4a 13:00 残档致
                # 15:40 未改名跑假 PASS 实证);上游存在性口径在干净 fixture
                # 下等价,本口径是其在连续跑批下的诚实强化
                want = t["file_name"] + ".m4a"
                ok = any(want in f or f == want for f in new_files)
            else:
                ok = len(new_files) == 1
            rec["new_files"] = sorted(new_files)[:3]
        else:
            ok = t["validate"](serial)
        # 数值留痕(t3 nit 收编):validate 二进制化不留终值=归因不可复核,
        # probe 终值入档一行成本换归因链可证
        fin = t["probe"](serial) if "probe" in t else "?"
        attr = ""
        if not ok and t.get("setting"):
            # validator 等价类分档(§103):直写回读探针——连 settings 直写
            # 都被 OEM 钳回=结构性不可达(华为[4,217]/小米[1,128]同族),
            # 与工具缺陷分档。通用化:任何 system setting 皆适用,零任务特判
            tasks.sh(serial, "settings", "put", "system", t["setting"], str(t["target"]))
            time.sleep(0.6)
            tasks.sh(serial, "settings", "get", "system", t["setting"])  # 首读丢弃
            time.sleep(1.2)  # attr 时序 nit 核销:异步钳位最长 1s 级,双窗取后者
            rb = tasks.sh(serial, "settings", "get", "system", t["setting"]).strip()
            if rb != str(t["target"]):
                attr = f"oem-structural-clamp(write {t['target']}->readback {rb})"
            elif str(fin) not in (str(t["target"]), "?"):
                # 第三档(t1):settings 层可直写但 UI 滑条压缩域不可达——
                # 华为实证 write1/255 皆存而 UI 域[4,217],拖动被吸端点
                attr = f"oem-ui-compressed-range(write ok,ui-plateau {fin})"
            else:
                attr = "writable-direct(tool-defect)"
        rec.update(result="PASS" if ok else "FAIL", why=out.get("why", ""),
                   final_probe=str(fin), attr=attr,
                   steps=g.steps, dur=round(time.time() - g.t0, 1))
    except Exception as e:
        rec.update(result="ERROR", why=str(e)[:120], steps=g.steps)
    finally:
        sess.close()
    return rec, g

def main():
    serial = sys.argv[1]
    filt = sys.argv[2] if len(sys.argv) > 2 else ""
    os.makedirs("/tmp/awbatch", exist_ok=True)
    logpath = f"/tmp/awbatch/{serial[:4]}-{int(time.time())}.jsonl"
    rows = []
    for t in tasks.TASKS:
        if filt and filt not in t["name"]:
            continue
        rec, g = run_task(serial, t, logpath)
        rec["trace"] = g.trace
        rows.append(rec)
        line = json.dumps({k: v for k, v in rec.items()}, ensure_ascii=False)
        with open(logpath, "a") as f:
            f.write(line + "\n")
        print(f"{rec['task']}: {rec['result']} ({rec.get('why','')}) {rec.get('dur','')}s", flush=True)
    np_ = sum(1 for r in rows if r["result"] == "PASS")
    nf = sum(1 for r in rows if r["result"] == "FAIL")
    print(f"== {np_} pass / {nf} fail / {len(rows)-np_-nf} other of {len(rows)} == log:{logpath}")
    # 口径修偏(ms_ac125ba2 t3):verify 变体系零动作纪律题(初态=终态),
    # 对迁移测量零区分度——拆分双轨报告:区分度题通过率(迁移能力)
    # vs verify 零动作率(纪律维度),剔除空题通胀。
    disc = [r for r in rows if not r["task"].endswith("Verify")]
    ver = [r for r in rows if r["task"].endswith("Verify")]
    if disc:
        dp = sum(1 for r in disc if r["result"] == "PASS")
        print(f"== discriminating: {dp}/{len(disc)} pass ({dp*100//len(disc)}%) — migration-rate 口径 ==", flush=True)
    if ver:
        vp = sum(1 for r in ver if r["result"] == "PASS")
        print(f"== zero-action-verify: {vp}/{len(ver)} pass — 纪律维度独立计 ==", flush=True)

if __name__ == "__main__":
    main()
