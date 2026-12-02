#!/usr/bin/env python3
"""子集跑批器——全输出落盘取证(t7 纪律)。用法: runner.py <serial> [任务名过滤]"""
import sys, time, json, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import awdrive, tasks

def run_task(serial, t, log):
    g = awdrive.Guardrails(max_steps=12, timeout_s=120)
    sess = awdrive.Session(serial)
    rec = {"task": t["name"], "serial": serial}
    try:
        t["setup"](serial)
        time.sleep(1.0)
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
                # 上游口径:精确 <file_name>.m4a 存在(扩展名 OEM 适配同语义)
                want = t["file_name"] + ".m4a"
                ok = any(want in f or f == want for f in tasks.probe_recordings(serial, t["_ch"]))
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

if __name__ == "__main__":
    main()
