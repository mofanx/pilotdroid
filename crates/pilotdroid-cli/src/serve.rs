//! `pilotdroid serve` — stdio JSON-RPC tool layer (ADR-007).
//!
//! MCP-compatible minimal surface: `initialize` →
//! `notifications/initialized` → `tools/list` → `tools/call`, one
//! JSON message per line. **Requests are processed strictly in arrival
//! order on a single thread** — the in-process serial queue is what
//! makes concurrent `tools/call` pipelining safe: frames on the control
//! socket can never interleave because there is exactly one writer per
//! request/response pair (§4.6 single in-flight). Callers wanting
//! parallelism get queued, not corrupted.
//!
//! stdout carries ONLY JSON-RPC responses — every banner/diagnostic
//! goes to stderr (agent callers parse stdout byte-for-byte).

use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use anyhow::{Context, Result};
use pilotdroid_adb::AdbTransport;
use pilotdroid_agent::{valid_sync_path, ElemInfo, MediaEvent, ScrollDir, Session};
use pilotdroid_proto::payload::*;
use serde_json::{json, Map, Value};

use crate::som;

/// Media-poll cadence while push-armed watchers exist (serve stays
/// single-writer: the demux happens between requests on the loop
/// thread, so notification frames can never tear a response frame).
const PUSH_POLL_MS: u64 = 150;
/// Events consumed by the push demux but not deliverable (non-push
/// watcher hit, frame, or a failed notification write) stay pullable
/// through `watch_events` — the documented degrade path.
const PENDING_CAP: usize = 64;

/// OCR low-confidence watermark behind the W5 ③ degrade hints
/// (tap_text `confidence_note` / zero-hit `hint` / describe_screen
/// `ocr_quality_note`). 经验分界:W2a 对拍语料中 fast 态 menu 检出
/// 76.4%,误读块 conf 分布集中在 ~0.8 以下、真命中集中其上——经验值,
/// 实证调优空间入 nit。
const OCR_CONF_LOW: f32 = 0.85;

/// Ops allowed inside `verify_after.action` — side-effect or read ops
/// only; no batch/verify recursion, no stream/watch lifecycle tools
/// (their acks don't map onto the action result envelope).
const VERIFY_OPS: &[&str] = &[
    "tap",
    "long_click",
    "swipe",
    "swipe_points",
    "press",
    "set_text",
    "scroll",
    "pinch_in",
    "pinch_out",
    "app_start",
    "app_stop",
    "app_install",
    "app_uninstall",
    "app_clear",
    "exists",
    "query",
    "wait_for",
    "dump",
    "list_elements",
    "tap_index",
    "set_text_index",
    "screenshot",
];

/// MCP protocol revisions we implement, oldest → newest. Negotiation
/// is a whitelist: an offered version we don't implement gets our
/// newest back — echoing arbitrary offers would overclaim support.
pub const SUPPORTED_VERSIONS: &[&str] = &["2024-11-05", "2025-11-25"];

/// Pick the `protocolVersion` for the initialize response: echo a
/// supported offer, otherwise report our newest (clients must
/// tolerate a different version than they proposed).
fn negotiate_version(offered: Option<&str>) -> &'static str {
    if let Some(v) = offered {
        if let Some(&sv) = SUPPORTED_VERSIONS.iter().find(|&&s| s == v) {
            return sv;
        }
    }
    SUPPORTED_VERSIONS[SUPPORTED_VERSIONS.len() - 1]
}

/// Serve loop: read JSON-RPC requests from `inp`, write responses to
/// `out`. `initialize` attempts `connect` once to fill
/// `serverInfo.agentVer` (null when the device is unreachable — the
/// handshake stays device-free); the first `tools/call` (re)connects
/// on demand. `transport` mints a fresh agent-free transport for the
/// pure-adb tools (push/pull — adb sync binary frames need no live
/// agent conn, so they must not pay for or depend on `connect`).
pub fn run<T: AdbTransport, R: std::io::BufRead + Send + 'static, W: Write>(
    inp: R,
    out: &mut W,
    initial_serial: Option<String>,
    mut connect: impl FnMut(&str) -> Result<Session<T>>,
    mut list_devs: impl FnMut() -> Result<Vec<(String, String)>>,
    mut transport: impl FnMut() -> Result<T>,
) -> Result<()> {
    let mut session: Option<Session<T>> = None;
    // Current target device — `select_device` rebinds it mid-session
    // (process-lifetime binding to the spawn-time serial was the M32
    // pain: switching phones meant editing MCP config + a restart).
    let mut cur_serial = initial_serial;
    // Element snapshot backing tap_index/set_text_index — refreshed by
    // list_elements AND the describe_screen/screenshot_annotated
    // perception ops (they fill it from the SAME dump their output
    // came from — describe→tap_index consumes one layout atomically).
    // Indexes are meaningless across snapshots.
    // (elements, layout signature, focused pkg at snapshot time, source).
    let mut snapshot: Option<Snap> = None;
    // Armed async watchers: watch_id → the re-armable rule (selector,
    // action, push flag, epoch tag). `push=true` (watch_arm arg) routes
    // a hit to an MCP notification instead of only the watch_events
    // pull — Track A demux, overriding the M26 defer.
    let mut armed: HashMap<u32, ArmedRule> = HashMap::new();
    // Recovery epoch observed from Session::generation() — the t14
    // watchdog reconnects transparently, but a restarted agent
    // re-allocates watch ids from scratch: rules in `armed` tagged with
    // an older gen are re-armed on the new agent (watch_id remapped),
    // stale buffered hits dropped, and the client notified via
    // notifications/pilotdroid/session_recovered.
    let mut epoch: u64 = 0;
    // Media events consumed by the demux that weren't pushed — pullable
    // via watch_events (degrade path). Bounded: a client that never
    // pulls shouldn't grow memory forever.
    let mut pending: VecDeque<MediaEvent> = VecDeque::new();
    // Media-demux liveness flag: suppress repeated warnings while the
    // conn stays broken; armed rules are kept (not dropped) so the next
    // epoch change re-arms them once the agent heals.
    let mut demux_dead = false;
    // OCR sidecar 惰性 spawn——首个 ocr:true 调用才付引擎加载;
    // 不用 OCR 的会话零成本。
    let mut ocr_sidecar: Option<OcrSidecar> = None;

    // stdin → channel: lines() blocks forever otherwise, and the demux
    // needs timed wakeups while push-armed watchers exist. The reader
    // thread only reads; stdout stays single-writer on this thread.
    let (tx, rx) = mpsc::channel::<std::io::Result<String>>();
    std::thread::spawn(move || {
        for line in inp.lines() {
            let done = line.is_err();
            if tx.send(line).is_err() || done {
                break;
            }
        }
    });

    let result = loop {
        if let Some(s) = session.as_mut() {
            // Epoch check first: a control op during the previous
            // iteration may have healed a dead agent — watchers armed on
            // it are dead agent-side, so re-arm them from their stored
            // selectors (watch_id remapped to the new allocation).
            let cur_gen = s.generation();
            if cur_gen != epoch {
                epoch = cur_gen;
                // Buffered hits from the dead epoch reference dead ids —
                // drop them (toasts/frames stay pullable).
                while let Some(ev) = s.pop_stashed() {
                    if !matches!(ev, MediaEvent::WatchHit(_)) {
                        push_pending(&mut pending, ev);
                    }
                }
                pending.retain(|e| !matches!(e, MediaEvent::WatchHit(_)));
                let mut stale_n = 0usize;
                let mut rearmed = 0usize;
                let mut failed = 0usize;
                let old = std::mem::take(&mut armed);
                if old.iter().any(|(_, r)| r.gen != cur_gen) {
                    // Best effort pre-attach so early hits aren't dropped.
                    let _ = s.watch_attach();
                }
                for (id, mut rule) in old {
                    if rule.gen == cur_gen {
                        armed.insert(id, rule);
                        continue;
                    }
                    stale_n += 1;
                    match s.watch_arm(rule.sel.clone(), &rule.action, rule.timeout_ms) {
                        Ok(ack) => {
                            // Tag the gen observed *after* the call — a
                            // re-arm can itself trigger another recovery
                            // (double-fault corner), and the id belongs
                            // to the newest agent.
                            rule.gen = s.generation();
                            rule.dead_rearms = 0; // fresh agent, fresh budget
                            armed.insert(ack.watch_id, rule);
                            rearmed += 1;
                        }
                        Err(_) => failed += 1,
                    }
                }
                let note = json!({
                    "jsonrpc": "2.0",
                    "method": "notifications/pilotdroid/session_recovered",
                    "params": {
                        "generation": cur_gen,
                        "stale_watchers": stale_n,
                        "rearmed": rearmed,
                        "rearm_failed": failed,
                    },
                });
                if let Err(e) = write_resp(out, &note) {
                    break Err(e);
                }
                if stale_n > 0 {
                    eprintln!(
                        "pilotdroid-serve: agent recovered — {stale_n} stale watcher(s), \
                         {rearmed} re-armed, {failed} failed"
                    );
                }
                demux_dead = false;
            }
            // Stash drain (socket-free): hits/toasts that interleaved
            // into the media conn while a frame stream was active were
            // sorted into the session stash by stream_read/stream_stop —
            // push them here so notifications keep flowing mid-stream
            // instead of waiting for a pull or stream end.
            let drain: Result<()> = loop {
                let Some(ev) = s.pop_stashed() else {
                    break Ok(());
                };
                if let Err(e) = route_event(out, &mut pending, &mut armed, ev, s) {
                    break Err(e);
                }
            };
            if let Err(e) = drain {
                break Err(e);
            }
        }
        // Push demux (Track A): while any watcher is armed with
        // push=true, poll the media channel between requests. Gated on
        // !streaming — frames and hits share ch=1, and consuming frames
        // here would starve stream_read; interleaved events still reach
        // the client via the stash drain above.
        let push_active = armed.values().any(|r| r.push);
        if push_active {
            if let Some(s) = session.as_mut() {
                if !s.is_streaming() {
                    match s.watch_recv(Some(PUSH_POLL_MS)) {
                        Ok(ev) => {
                            demux_dead = false;
                            if let Err(e) = route_event(out, &mut pending, &mut armed, ev, s) {
                                break Err(e);
                            }
                        }
                        Err(pilotdroid_agent::AgentError::Timeout) => {}
                        Err(e) => {
                            // Media socket broken — keep armed rules: the
                            // epoch change from watch_recv's heal will
                            // re-arm them; warn only once per broken
                            // streak.
                            if !demux_dead {
                                demux_dead = true;
                                eprintln!("pilotdroid-serve: watch push demux paused: {e}");
                            }
                        }
                    }
                }
            }
        }
        let line = if push_active {
            match rx.recv_timeout(Duration::from_millis(PUSH_POLL_MS)) {
                Ok(l) => l?,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                // Client stdin EOF → disconnect: disarm below, exit clean.
                Err(mpsc::RecvTimeoutError::Disconnected) => break Ok(()),
            }
        } else {
            match rx.recv() {
                Ok(l) => l?,
                Err(mpsc::RecvError) => break Ok(()),
            }
        };
        if line.trim().is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                write_resp(
                    out,
                    &json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":format!("parse error: {e}")}}),
                )?;
                continue;
            }
        };
        let method = req.get("method").and_then(Value::as_str).unwrap_or("");
        // Notifications carry no id and must never get a response.
        let Some(id) = req.get("id").cloned() else {
            continue;
        };
        let resp = match method {
            "initialize" => {
                let pv = negotiate_version(
                    req.pointer("/params/protocolVersion")
                        .and_then(Value::as_str),
                );
                // One handshake exposes both version namespaces
                // (docs/02 §7): serverInfo.version = host crate,
                // agentVer = on-device jar build from HELLO. Connect
                // eagerly so the field is populated when the device is
                // reachable; null keeps the handshake device-free.
                let agent_ver = match session.as_ref() {
                    Some(s) => s.agent_ver().map(str::to_string),
                    None => match cur_serial.as_deref().map(&mut connect) {
                        Some(Ok(s)) => {
                            let v = s.agent_ver().map(str::to_string);
                            session = Some(s);
                            v
                        }
                        _ => None,
                    },
                };
                ok(
                    id,
                    json!({
                        "protocolVersion": pv,
                        "capabilities": {"tools": {"listChanged": false}},
                        "serverInfo": {
                            "name": "pilotdroid",
                            "version": env!("CARGO_PKG_VERSION"),
                            "agentVer": agent_ver,
                        },
                    }),
                )
            }
            "ping" => ok(id, json!({})),
            "tools/list" => ok(id, json!({"tools": tools()})),
            "resources/list" => ok(id, json!({"resources": []})),
            "prompts/list" => ok(id, json!({"prompts": []})),
            "tools/call" => {
                let name = req
                    .pointer("/params/name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let args = req
                    .pointer("/params/arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                // Device-scope tools are intercepted BEFORE the session
                // ensure: list_devices works device-free, and
                // select_device must drop/rebind the session itself.
                if name == "list_devices" {
                    let resp = match list_devs() {
                        Ok(devs) => ok(
                            id,
                            json!({
                                "content": [{"type": "text", "text": json!({
                                    "current": cur_serial,
                                    "devices": devs.iter().map(|(se, st)| json!({"serial": se, "state": st})).collect::<Vec<_>>(),
                                }).to_string()}],
                            }),
                        ),
                        Err(e) => tool_err(id, e),
                    };
                    write_resp(out, &resp)?;
                    continue;
                }
                if name == "select_device" {
                    let resp = select_device(
                        id,
                        &args,
                        &mut cur_serial,
                        &mut session,
                        &mut snapshot,
                        &mut armed,
                        &mut pending,
                        &mut demux_dead,
                        &mut epoch,
                        &mut connect,
                    );
                    write_resp(out, &resp)?;
                    continue;
                }
                let Some(se) = cur_serial.clone() else {
                    write_resp(
                        out,
                        &tool_err(
                            id,
                            anyhow::anyhow!(
                                "no device selected — this serve started unbound \
                                 (zero or multiple devices at spawn); call list_devices \
                                 then select_device{{serial}} first"
                            ),
                        ),
                    )?;
                    continue;
                };
                // push/pull are pure-adb tools: adb sync binary frames,
                // no agent conn needed — intercepted BEFORE the session
                // ensure so a dead/uninstalled agent never blocks file
                // transfer (same device-scope family as list_devices,
                // just serial-bound).
                if name == "push" || name == "pull" {
                    let resp = sync_tool(id, &name, &args, &se, &mut transport);
                    write_resp(out, &resp)?;
                    continue;
                }
                let s = match session.as_mut() {
                    Some(s) => s,
                    None => match connect(&se) {
                        Ok(s) => session.insert(s),
                        Err(e) => {
                            write_resp(out, &tool_err(id, e))?;
                            continue;
                        }
                    },
                };
                let (v, dead) = {
                    let mut st = ServeState {
                        snap: &mut snapshot,
                        armed: &mut armed,
                        pending: &mut pending,
                        ocr: &mut ocr_sidecar,
                    };
                    call_tool(s, id, &name, args, &mut st)
                };
                // Dead control conn (e.g. replaced by a newer conn —
                // ADR-007 last-connector-wins): drop it so the NEXT
                // tools/call lazily reconnects and re-claims the agent,
                // instead of this serve process erroring every call on a
                // socket that can never recover.
                if dead {
                    eprintln!(
                        "pilotdroid-serve: control conn lost — likely replaced \
                         by another client (last-connector-wins, ADR-007); \
                         will reconnect on next call \
                         (safe to ignore on first connection)"
                    );
                    session = None;
                }
                write_resp(out, &v)?;
                continue;
            }
            _ => err(id, -32601, &format!("method not found: {method}")),
        };
        if let Err(e) = write_resp(out, &resp) {
            break Err(e);
        }
    };
    // Client disconnect or write failure: disarm anything still armed —
    // the contract is armed rules must not outlive the MCP session that
    // created them (agent also reaps on conn close; explicit is belt&
    // braces for watchers armed on a shared/stale conn).
    if let Some(s) = session.as_mut() {
        for wid in armed.keys() {
            let _ = s.watch_disarm(*wid);
        }
    }
    result
}

fn ok(id: Value, result: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"result":result})
}

fn err(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

/// Transport-level dead conn: the socket went EOF/reset (incl. being
/// replaced by a newer control conn — ADR-007). Deliberately does NOT
/// include `AgentError::Timeout` — a slow read on a live session is
/// transient, not fatal.
fn is_dead_conn(e: &anyhow::Error) -> bool {
    matches!(
        e.downcast_ref::<pilotdroid_agent::AgentError>(),
        Some(pilotdroid_agent::AgentError::Io(_))
    )
}

fn tool_err(id: Value, e: anyhow::Error) -> Value {
    ok(
        id,
        json!({
            "content": [{"type":"text","text":format!("{e:#}")}],
            "isError": true,
        }),
    )
}

fn tool_ok(id: Value, result: Value) -> Value {
    ok(
        id,
        json!({
            "content": [{"type":"text","text":serde_json::to_string(&result).unwrap_or_default()}],
            "isError": false,
        }),
    )
}

fn write_resp<W: Write>(out: &mut W, v: &Value) -> Result<()> {
    writeln!(out, "{v}")?;
    out.flush().context("stdout write")
}

/// Buffer a demuxed-but-unpushed media event for the watch_events pull
/// path; oldest evicted past PENDING_CAP.
fn push_pending(pending: &mut VecDeque<MediaEvent>, ev: MediaEvent) {
    if pending.len() >= PENDING_CAP {
        pending.pop_front();
    }
    pending.push_back(ev);
}

/// An armed watcher plus the payload needed to re-arm it after a
/// session recovery — the restarted agent re-allocates watch ids, so
/// `gen` tags which recovery epoch the id belongs to (a watcher armed
/// on the current agent is kept; anything older is re-armed).
struct ArmedRule {
    push: bool,
    sel: Selector,
    action: String,
    timeout_ms: Option<u64>,
    gen: u64,
    /// Bounded abnormal-death re-arms within one epoch (watch_dead
    /// path) — reset when the epoch re-arm gives the rule a fresh agent.
    dead_rearms: u8,
}

/// Re-arm a watcher that died abnormally (watch_dead ui_event) —
/// bounded per rule (`dead_rearms` cap) so a crash-looping selector
/// can't storm ARM calls between recovery epochs. Mutates `params`
/// with the outcome; caller re-inserts nothing — this fn owns the map.
fn rearm_dead<T: AdbTransport>(
    s: &mut Session<T>,
    armed: &mut HashMap<u32, ArmedRule>,
    dead_id: u32,
    params: &mut serde_json::Map<String, Value>,
) {
    params.insert("armed".into(), json!(true));
    let Some(mut rule) = armed.remove(&dead_id) else {
        return;
    };
    if rule.dead_rearms >= 2 {
        params.insert("rearm_capped".into(), json!(true));
        armed.insert(dead_id, rule); // keep for the next epoch heal
        return;
    }
    match s.watch_arm(rule.sel.clone(), &rule.action, rule.timeout_ms) {
        Ok(ack) => {
            rule.gen = s.generation();
            rule.dead_rearms += 1;
            armed.insert(ack.watch_id, rule);
            params.insert("rearmed".into(), json!(true));
            params.insert("new_watch_id".into(), json!(ack.watch_id));
        }
        Err(e) => {
            params.insert("rearm_failed".into(), json!(e.to_string()));
            armed.insert(dead_id, rule); // keep for the next epoch heal
        }
    }
}

/// Route a demuxed/stashed media event: a WatchHit on a push-armed
/// watcher and ambient Toast events become MCP notifications; anything
/// else buffers into the watch_events pull path. A fired watcher is
/// one-shot agent-side — removed from `armed` either way. A WatchDead
/// is always notified (armed→dead must never be silent) and triggers
/// a bounded auto re-arm of the still-armed rule.
fn route_event<W: Write, T: AdbTransport>(
    out: &mut W,
    pending: &mut VecDeque<MediaEvent>,
    armed: &mut HashMap<u32, ArmedRule>,
    ev: MediaEvent,
    s: &mut Session<T>,
) -> Result<()> {
    match ev {
        MediaEvent::WatchHit(h) => {
            let want_push = armed.remove(&h.watch_id).map(|r| r.push).unwrap_or(false);
            if want_push {
                let note = json!({
                    "jsonrpc": "2.0",
                    "method": "notifications/pilotdroid/watch_hit",
                    "params": h,
                });
                if let Err(e) = write_resp(out, &note) {
                    // stdout dead — buffer then bail (the event stays
                    // consistent for the pull path).
                    push_pending(pending, MediaEvent::WatchHit(h));
                    return Err(e);
                }
            } else {
                push_pending(pending, MediaEvent::WatchHit(h));
            }
        }
        MediaEvent::Toast(t) => {
            let note = json!({
                "jsonrpc": "2.0",
                "method": "notifications/pilotdroid/toast",
                "params": t,
            });
            if let Err(e) = write_resp(out, &note) {
                push_pending(pending, MediaEvent::Toast(t));
                return Err(e);
            }
        }
        MediaEvent::WatchDead(d) => {
            let mut params = serde_json::Map::from_iter([
                ("watch_id".into(), json!(d.watch_id)),
                ("waited_ms".into(), json!(d.waited_ms)),
                ("error".into(), json!(d.error)),
            ]);
            if armed.contains_key(&d.watch_id) {
                rearm_dead(s, armed, d.watch_id, &mut params);
            }
            let note = json!({
                "jsonrpc": "2.0",
                "method": "notifications/pilotdroid/watch_dead",
                "params": Value::Object(params),
            });
            if let Err(e) = write_resp(out, &note) {
                push_pending(pending, MediaEvent::WatchDead(d));
                return Err(e);
            }
        }
        ev => push_pending(pending, ev),
    }
    Ok(())
}

// ---- tool dispatch ----------------------------------------------------------

/// Selector fields arrive flat in `arguments` (u2-style kw args).
fn selector_of(args: &Value) -> Selector {
    Selector {
        text: str_arg(args, "text"),
        id: str_arg(args, "id"),
        desc: str_arg(args, "desc"),
        class: str_arg(args, "className").or_else(|| str_arg(args, "class")),
        scrollable: args.get("scrollable").and_then(Value::as_bool),
        pkg: str_arg(args, "packageName").or_else(|| str_arg(args, "pkg")),
        index: args.get("index").and_then(Value::as_u64).map(|v| v as u32),
    }
}

fn str_arg(args: &Value, k: &str) -> Option<String> {
    args.get(k).and_then(Value::as_str).map(String::from)
}

fn num_arg(args: &Value, k: &str) -> Option<f64> {
    args.get(k).and_then(Value::as_f64)
}

/// settle opt-in 静止闸(ledger §151 层位裁决):感知动作前截图哈希
/// 轮询,连续两帧一致=屏幕静止。spike 实证(T3 n=20 双臂):无闸冷启
/// 首发失败族清零,税 ~1.7s/跑只在动画期支付——静止态一次即出。
/// 只做 opt-in 感知侧:注入路径不征税;verify_after 的 settle_ms 是
/// 固定 sleep 语义不同族。返回 (耗时ms, 是否静止收口)。
fn settle_wait<T: AdbTransport>(s: &mut Session<T>, budget_ms: u64) -> Result<(u64, bool)> {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let t0 = std::time::Instant::now();
    let mut last: Option<u64> = None;
    loop {
        // 低价探测帧:半尺寸低质 jpeg —— 哈希只对一致性敏感,画质无关。
        let (_f, bytes) = s.screenshot(None, 50, Some(0.5))?;
        let mut h = DefaultHasher::new();
        bytes.hash(&mut h);
        let cur = h.finish();
        if Some(cur) == last {
            return Ok((t0.elapsed().as_millis() as u64, true));
        }
        last = Some(cur);
        if t0.elapsed().as_millis() as u64 >= budget_ms {
            return Ok((t0.elapsed().as_millis() as u64, false));
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
}

/// settle 参数读取 + 执行,调用点一行接线。返回 None = 未开启。
fn settle_if_asked<T: AdbTransport>(
    args: &Value,
    s: &mut Session<T>,
) -> Result<Option<(u64, bool)>> {
    if args.get("settle").and_then(Value::as_bool).unwrap_or(false) {
        let budget = num_arg(args, "settle_budget_ms")
            .map(|v| v as u64)
            .unwrap_or(2000);
        Ok(Some(settle_wait(s, budget)?))
    } else {
        Ok(None)
    }
}

/// OCR sidecar — rapidocr python 常驻子进程,stdio JSON-lines 协议。
/// 架构决策(ledger §73):python sidecar+`pilotdroid[ocr]` 可选 extra,
/// 零隐式重依赖;brew/纯二进制用户装 python+extra 即可,缺失时诚实
/// 降级+可行动 hint,绝不静默回退 tesseract(W2a 矩阵实证 9.8% 死区)。
/// 引擎一次性加载摊销到进程生命周期——每次调用 spawn 会付 2-4s
/// 引擎初始化,感知周期预算直接死刑。
pub struct OcrSidecar {
    child: std::process::Child,
    stdin: std::process::ChildStdin,
    stdout: std::io::BufReader<std::process::ChildStdout>,
}

impl OcrSidecar {
    /// 探测+spawn——sidecar 打印 {"ready":true} 首行才算可用。
    /// 失败(无 python3/无 rapidocr)返回 None,调用侧走降级 hint。
    fn spawn() -> Option<Self> {
        use std::process::{Command, Stdio};
        let mut child = Command::new("python3")
            .args(["-m", "pilotdroid.ocrsidecar"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null()) // rapidocr INFO 日志 noise——协议只在 stdout
            .env("PYTHONUNBUFFERED", "1")
            .spawn()
            .ok()?;
        let stdin = child.stdin.take()?;
        let stdout = child.stdout.take()?;
        let mut reader = std::io::BufReader::new(stdout);
        let mut first = String::new();
        // 就绪行阻塞读——sidecar 引擎加载 1-3s;python 缺失/崩溃时
        // EOF 或错误立即返回,不会挂住(进程退出即 EOF)。
        use std::io::BufRead;
        match reader.read_line(&mut first) {
            Ok(0) | Err(_) => {
                let _ = child.kill();
                return None;
            }
            Ok(_) => {}
        }
        if !first.contains("\"ready\"") {
            let _ = child.kill();
            return None;
        }
        Some(OcrSidecar {
            child,
            stdin,
            stdout: reader,
        })
    }

    /// 一帧 OCR:写入请求行,读回应行。items bounds 已是原分辨率。
    fn scan(&mut self, png: &std::path::Path, mode: &str) -> Result<(Vec<som::OcrBlock>, u64)> {
        use std::io::{BufRead, Write};
        let req = serde_json::json!({"png": png, "mode": mode});
        writeln!(self.stdin, "{}", req).context("sidecar write")?;
        self.stdin.flush().ok();
        let mut line = String::new();
        let n = self.stdout.read_line(&mut line).context("sidecar read")?;
        if n == 0 {
            anyhow::bail!("ocr sidecar exited");
        }
        let v: Value = serde_json::from_str(&line).context("sidecar json")?;
        if let Some(e) = v.get("error") {
            anyhow::bail!("ocr sidecar: {}", e.as_str().unwrap_or("error"));
        }
        let lat = v.get("latency_ms").and_then(Value::as_u64).unwrap_or(0);
        let items = v
            .get("items")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let blocks = items
            .iter()
            .filter_map(|it| {
                let g = |k: &str| it.get(k).and_then(Value::as_i64).map(|v| v as i32);
                Some(som::OcrBlock {
                    text: it.get("text")?.as_str()?.to_string(),
                    bounds: [g("x0")?, g("y0")?, g("x1")?, g("y1")?],
                    conf: it.get("conf").and_then(Value::as_f64).unwrap_or(0.0) as f32,
                })
            })
            .collect();
        Ok((blocks, lat))
    }
}

impl Drop for OcrSidecar {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

/// serve 会话可变状态束——call_tool 穿线用(snap/armed/pending/ocr),
/// 避免参数随面膨胀(clippy too_many_arguments 红线)。
struct ServeState<'a> {
    snap: &'a mut Option<Snap>,
    armed: &'a mut HashMap<u32, ArmedRule>,
    pending: &'a mut VecDeque<MediaEvent>,
    ocr: &'a mut Option<OcrSidecar>,
}

/// Index-snapshot payload: interactive elements + layout signature +
/// focused pkg at snapshot time + provenance (`list_elements`/
/// `describe_screen`/`screenshot_annotated`) for error messages.
type Snap = (
    Vec<pilotdroid_agent::ElemInfo>,
    u64,
    Option<String>,
    &'static str,
    // Device serial the snapshot was taken on — element indexes are
    // per-device state; consuming them after select_device without a
    // fresh observe must fail loudly, not tap the wrong phone.
    String,
);

/// Snapshot staleness guard for index ops: the focused package and the
/// layout signature must match the snapshot's — a changed screen means
/// the cached indexes point at the wrong bounds. Fails closed: a wrong
/// tap is more expensive than a re-list.
fn check_snapshot<T: AdbTransport>(
    s: &mut Session<T>,
    snap: &Snap,
    want_i: Option<usize>,
) -> Result<()> {
    let src = snap.3;
    anyhow::ensure!(
        snap.4 == s.serial(),
        "snapshot belongs to device {} but the session is on {} —          re-observe (list_elements/describe_screen) after select_device",
        snap.4,
        s.serial()
    );
    // W5 ②: stale errors carry the drift type, the triggering
    // element's last-known state (when an index op triggered the
    // guard — snap.0 IS the snapshot vector, so tap_index/
    // set_text_index context is always reachable here) and the
    // recovery recipe — a bare "stale" forced the AI to guess which
    // re-observe step it needed.
    const REOBSERVE: &str =
        "re-observe with describe_screen/list_elements, then retry with fresh index";
    let tgt = stale_target(snap, want_i);
    let cur_pkg = s.app_current().ok().flatten().map(|(p, _)| p);
    anyhow::ensure!(
        cur_pkg == snap.2,
        "snapshot stale — focused app changed ({:?} → {cur_pkg:?}); diff=pkg{tgt}; {REOBSERVE}",
        snap.2
    );
    // one dump yields both the layout signature AND the element list.
    let cur = s.list_elements(true)?;
    anyhow::ensure!(
        cur.layout_sig == snap.1,
        "snapshot stale — layout changed since {src}; diff=layout{tgt}; {REOBSERVE}"
    );
    if let Some(i) = want_i {
        // Signature deliberately ignores text (a ticking clock must not
        // invalidate a position snapshot) — so two screens sharing tree
        // GEOMETRY but not content COLLIDE (e.g. ApiDemos main list →
        // App sublist: same ListView, same row bounds, different texts).
        // Verify the tap target itself still matches: you must tap the
        // element you observed, not whatever occupies its slot now.
        if let (Some(old), Some(new)) = (snap.0.get(i), cur.elements.get(i)) {
            anyhow::ensure!(
                old.class == new.class && old.text == new.text && old.desc == new.desc,
                "snapshot stale — element {i} changed since {src} \
                 ('{}' → '{}'); diff=element{tgt}; {REOBSERVE}",
                old.text,
                new.text
            );
        }
    }
    Ok(())
}

/// W5 ② stale-error element context: the triggering element's
/// last-known state as compact JSON-ish suffix — empty fields elided
/// (有则给,无则略;ElemInfo carries no resource-id, so `class` stands
/// in as the identity hint). Empty string when the caller is not an
/// index op or the index is out of the snapshot — never fabricated.
fn stale_target(snap: &Snap, want_i: Option<usize>) -> String {
    let Some(i) = want_i else {
        return String::new();
    };
    let Some(e) = snap.0.get(i) else {
        return String::new();
    };
    let mut parts = Vec::new();
    if !e.text.is_empty() {
        parts.push(format!("text:{:?}", e.text));
    }
    if !e.class.is_empty() {
        parts.push(format!("class:{}", e.class));
    }
    let [l, t, r, b] = e.bounds;
    parts.push(format!("bounds:[{l},{t},{r},{b}]"));
    format!("; target={{{}}}", parts.join(","))
}

/// Fill the index snapshot from a dump a perception op just took —
/// `describe_screen`/`screenshot_annotated` call this so `tap_index{i}`
/// consumes the SAME layout their output described (closes the
/// describe→tap TOCTOU: no second dump can diverge in between).
/// `src` tags provenance for stale/out-of-range error messages.
fn fill_snap<T: AdbTransport>(
    s: &mut Session<T>,
    xml: &str,
    snap: &mut Option<Snap>,
    src: &'static str,
) {
    let sn = Session::<T>::list_elements_from(xml, true);
    let pkg = s.app_current().ok().flatten().map(|(p, _)| p);
    *snap = Some((sn.elements, sn.layout_sig, pkg, src, s.serial().to_string()));
}

/// `push`/`pull` — file transfer over the adb sync binary protocol.
/// Deliberately transport-only: sync frames are length-prefixed binary,
/// never shell-parsed, so no agent conn and no shell-validation family
/// apply. Both paths still pass `valid_sync_path` — the local path has
/// no injection surface either (host-side fs only), but same-layer
///收口 keeps the audit story uniform (NUL/control rejection is about
/// frame integrity and log safety, not injection). Errors from the adb
/// layer (remote missing, permission denied) surface verbatim.
fn sync_tool<T: AdbTransport>(
    id: Value,
    name: &str,
    args: &Value,
    serial: &str,
    transport: &mut impl FnMut() -> Result<T>,
) -> Value {
    let r = (|| -> Result<Value> {
        let local = str_arg(args, "local").with_context(|| format!("{name} needs local"))?;
        let remote = str_arg(args, "remote").with_context(|| format!("{name} needs remote"))?;
        let local = valid_sync_path(&local).map_err(anyhow::Error::from)?;
        let remote = valid_sync_path(&remote).map_err(anyhow::Error::from)?;
        let mut t = transport().context("minting adb transport")?;
        match name {
            "push" => {
                let lp = std::path::Path::new(local);
                let meta = std::fs::metadata(lp)
                    .with_context(|| format!("local file not readable: {}", lp.display()))?;
                anyhow::ensure!(
                    meta.is_file(),
                    "push local is not a regular file: {}",
                    lp.display()
                );
                t.push(serial, lp, remote)
                    .with_context(|| format!("pushing {} -> {serial}:{remote}", lp.display()))?;
                Ok(json!({
                    "ok": true,
                    "bytes": meta.len(),
                    "local": local,
                    "remote": remote,
                    "serial": serial,
                }))
            }
            _ => {
                // pull — adb semantics: a local path that is an existing
                // DIRECTORY receives the file under the remote basename
                // inside it; anything else is the destination file path.
                let mut lp = std::path::PathBuf::from(local);
                if lp.is_dir() {
                    let base = remote
                        .rsplit('/')
                        .find(|s| !s.is_empty())
                        .context("pull remote has no file basename")?;
                    lp.push(base);
                }
                t.pull(serial, remote, &lp)
                    .with_context(|| format!("pulling {serial}:{remote} -> {}", lp.display()))?;
                let bytes = std::fs::metadata(&lp).map(|m| m.len()).unwrap_or(0);
                Ok(json!({
                    "ok": true,
                    "bytes": bytes,
                    "remote": remote,
                    "local": lp.to_string_lossy(),
                    "serial": serial,
                }))
            }
        }
    })();
    match r {
        Ok(v) => tool_ok(id, v),
        Err(e) => tool_err(id, e),
    }
}

/// `select_device` — rebind the session to another device mid-process.
/// Full state invalidation is the correctness core: snapshot element
/// indexes, armed watcher ids, buffered media events and the recovery
/// epoch are all per-device/per-agent state, so every piece is dropped
/// (and reported) instead of leaking across the switch. On connect
/// failure the target serial reverts — the next op lazily reconnects
/// the previous device instead of stranding the session on a dead one.
#[allow(clippy::too_many_arguments)]
fn select_device<T: AdbTransport>(
    id: Value,
    args: &Value,
    cur_serial: &mut Option<String>,
    session: &mut Option<Session<T>>,
    snapshot: &mut Option<Snap>,
    armed: &mut HashMap<u32, ArmedRule>,
    pending: &mut VecDeque<MediaEvent>,
    demux_dead: &mut bool,
    epoch: &mut u64,
    connect: &mut impl FnMut(&str) -> Result<Session<T>>,
) -> Value {
    let target = match args.get("serial").and_then(Value::as_str) {
        Some(se) if !se.is_empty() => se.to_string(),
        _ => {
            return tool_err(
                id,
                anyhow::anyhow!("select_device: missing 'serial' — see list_devices"),
            )
        }
    };
    if cur_serial.as_deref() == Some(target.as_str()) {
        let ver = session
            .as_ref()
            .and_then(|s| s.agent_ver().map(str::to_string));
        return ok(
            id,
            json!({
                "content": [{"type": "text", "text": json!({
                    "serial": target, "switched": false, "agentVer": ver,
                    "note": "already on this device",
                }).to_string()}],
            }),
        );
    }
    let prev = cur_serial.clone();
    let had_snap = snapshot.is_some();
    let n_watchers = armed.len();
    let n_pending = pending.len();
    // RAII: dropping the session tears down forwards/media for the old
    // device (mid-stream switch kills the stream — documented).
    drop(session.take());
    *snapshot = None;
    armed.clear();
    pending.clear();
    *demux_dead = false;
    *epoch = 0;
    *cur_serial = Some(target.clone());
    match connect(&target) {
        Ok(s) => {
            let ver = s.agent_ver().map(str::to_string);
            *session = Some(s);
            ok(
                id,
                json!({
                    "content": [{"type": "text", "text": json!({
                        "serial": target,
                        "switched": true,
                        "switched_from": prev,
                        "agentVer": ver,
                        "cleared": {
                            "snapshot": had_snap,
                            "watchers": n_watchers,
                            "buffered_events": n_pending,
                        },
                        "note": "indexes/watchers re-observe required — prior per-device state was invalidated",
                    }).to_string()}],
                }),
            )
        }
        Err(e) => {
            *cur_serial = prev.clone();
            let where_now = match &prev {
                Some(p) => format!("still on {p}"),
                None => "still unbound".to_string(),
            };
            tool_err(
                id,
                anyhow::anyhow!("select_device: connect to {target} failed ({e}) — {where_now}"),
            )
        }
    }
}

/// Returns the JSON-RPC response plus a "dead conn" flag — set when the
/// op failed on a transport-level socket error (`AgentError::Io`), in
/// which case the caller must drop the session so a later call reconnects.
fn call_tool<T: AdbTransport>(
    s: &mut Session<T>,
    id: Value,
    name: &str,
    args: Value,
    st: &mut ServeState,
) -> (Value, bool) {
    let r: std::result::Result<Value, anyhow::Error> =
        (|| -> std::result::Result<Value, anyhow::Error> {
            match name {
                "tap" => {
                    let mut a = json!(s.tap(
                        num_arg(&args, "x").unwrap_or(0.0) as f32,
                        num_arg(&args, "y").unwrap_or(0.0) as f32,
                    )?);
                    augment_injection_note(&mut a, 2);
                    Ok(a)
                }
                "long_click" => {
                    let mut a = json!(s.long_click(
                        num_arg(&args, "x").unwrap_or(0.0) as f32,
                        num_arg(&args, "y").unwrap_or(0.0) as f32,
                        num_arg(&args, "duration_ms").unwrap_or(500.0) as u64,
                    )?);
                    augment_injection_note(&mut a, 2);
                    Ok(a)
                }
                "swipe" => {
                    let mut a = json!(s.swipe(
                        num_arg(&args, "x1").unwrap_or(0.0) as f32,
                        num_arg(&args, "y1").unwrap_or(0.0) as f32,
                        num_arg(&args, "x2").unwrap_or(0.0) as f32,
                        num_arg(&args, "y2").unwrap_or(0.0) as f32,
                        num_arg(&args, "duration_ms").unwrap_or(300.0) as u64,
                    )?);
                    // swipe 契约 ok=events>0:仅完全失败(events:0)时附注,
                    // 中途 MOVE 丢失无可靠期望值不强判
                    if a.get("events").and_then(Value::as_i64) == Some(0) {
                        augment_injection_note(&mut a, 1);
                    }
                    Ok(a)
                }
                "swipe_points" => {
                    // points: [[x,y],...] or [{x,y},...] — both shapes
                    // accepted since JSON authors differ; >= 2 required.
                    let raw = args
                        .get("points")
                        .and_then(Value::as_array)
                        .context("swipe_points needs points array")?;
                    let mut pts = Vec::with_capacity(raw.len());
                    for (i, p) in raw.iter().enumerate() {
                        let (x, y) = if let Some(pair) = p.as_array() {
                            (
                                pair.first().and_then(Value::as_f64).unwrap_or(0.0),
                                pair.get(1).and_then(Value::as_f64).unwrap_or(0.0),
                            )
                        } else {
                            (
                                p.get("x").and_then(Value::as_f64).unwrap_or(0.0),
                                p.get("y").and_then(Value::as_f64).unwrap_or(0.0),
                            )
                        };
                        if x == 0.0 && y == 0.0 && i > 0 {
                            // (0,0) mid-path is almost certainly a malformed
                            // point — the screen origin is never a gesture
                            // waypoint. Reject loudly rather than inject a
                            // wild gesture to the corner.
                            anyhow::bail!("swipe_points point {i} looks malformed (0,0)");
                        }
                        pts.push((x as f32, y as f32));
                    }
                    let a = s.swipe_points(
                        &pts,
                        num_arg(&args, "duration_ms").unwrap_or(300.0) as u64,
                    )?;
                    Ok(json!(a))
                }
                "long_press_drag" => {
                    // additive MCP 暴露(§146 t1 发件面纠偏)——facade 组合码
                    // 透传:hold_ms 长按触发窗+drag_ms 拖拽段,单连贯手势。
                    let a = s.long_press_drag(
                        num_arg(&args, "x1").unwrap_or(0.0) as f32,
                        num_arg(&args, "y1").unwrap_or(0.0) as f32,
                        num_arg(&args, "x2").unwrap_or(0.0) as f32,
                        num_arg(&args, "y2").unwrap_or(0.0) as f32,
                        num_arg(&args, "hold_ms").unwrap_or(600.0) as u64,
                        num_arg(&args, "drag_ms").unwrap_or(400.0) as u64,
                    )?;
                    Ok(json!(a))
                }
                "press" => {
                    let a = s.press(
                        num_arg(&args, "keycode").unwrap_or(0.0) as u32,
                        args.get("meta").and_then(Value::as_u64).map(|v| v as u32),
                    )?;
                    Ok(json!(a))
                }
                "set_text" => {
                    s.set_text(
                        &str_arg(&args, "text").unwrap_or_default(),
                        args.get("clear").and_then(Value::as_bool).unwrap_or(true),
                    )?;
                    Ok(json!({"ok": true}))
                }
                "exists" => Ok(json!({"exists": s.exists(selector_of(&args))?})),
                "query" => Ok(json!(s.query(selector_of(&args))?)),
                "wait_for" => {
                    let (found, node) = s.wait_for(
                        selector_of(&args),
                        num_arg(&args, "timeout_ms").unwrap_or(5000.0) as u64,
                    )?;
                    Ok(json!({"found": found, "node": node}))
                }
                "dump" => Ok(json!({"xml": s.dump()?})),
                "list_elements" => {
                    let interactive = args
                        .get("interactive_only")
                        .and_then(Value::as_bool)
                        .unwrap_or(true);
                    let sn = s.list_elements(interactive)?;
                    let pkg = s.app_current().ok().flatten().map(|(p, _)| p);
                    let out = json!({
                        "count": sn.elements.len(),
                        "interactive_only": interactive,
                        "elements": sn.elements,
                    });
                    *st.snap = Some((
                        sn.elements,
                        sn.layout_sig,
                        pkg,
                        "list_elements",
                        s.serial().to_string(),
                    ));
                    Ok(out)
                }
                "tap_index" => {
                    let i = num_arg(&args, "i").context("tap_index needs i")? as usize;
                    let (els, _, _, src, _) = st.snap.as_ref().context(
                        "no element snapshot — call list_elements or describe_screen first",
                    )?;
                    check_snapshot(s, st.snap.as_ref().unwrap(), Some(i))?;
                    let e = els.get(i).with_context(|| {
                        format!(
                            "index {i} out of range — re-observe ({} cached from {src})",
                            els.len()
                        )
                    })?;
                    let [l, t, r, b] = e.bounds;
                    let a = s.tap((l + r) as f32 / 2.0, (t + b) as f32 / 2.0)?;
                    Ok(json!({"i": i, "bounds": e.bounds, "result": a}))
                }
                "tap_text" => {
                    // 单感知原子闭环(t1):一次 dump(+可选 OCR scan)内
                    // 完成匹配与点选——不消费快照,跨调用 TOCTOU 结构性
                    // 不存在;ocr_only 元素(i:None,不进 tap_index 快照
                    // 空间)在此获得唯一动作面。
                    let text = str_arg(&args, "text").context("tap_text needs text")?;
                    let exact = args.get("exact").and_then(Value::as_bool).unwrap_or(true);
                    let ocr_on = args.get("ocr").and_then(Value::as_bool).unwrap_or(false);
                    let stl = settle_if_asked(&args, s)?;
                    let xml = s.dump()?;
                    fill_snap(s, &xml, st.snap, "tap_text");
                    let els = if ocr_on {
                        if st.ocr.is_none() {
                            *st.ocr = OcrSidecar::spawn();
                        }
                        let Some(sc) = st.ocr.as_mut() else {
                            anyhow::bail!(
                                "rapidocr sidecar unavailable — install python3 + pip install pilotdroid[ocr] for ocr:true"
                            );
                        };
                        let tmp = std::env::temp_dir()
                            .join(format!("pilotdroid-ocr-{}.jpg", std::process::id()));
                        let mode = str_arg(&args, "ocr_mode").unwrap_or_else(|| "fast".into());
                        let (_f, _b) = s.screenshot(Some(&tmp), 95, Some(1.0))?;
                        let (blocks, _lat) = sc.scan(&tmp, &mode)?;
                        som::fused_elements(&xml, &blocks)
                    } else {
                        som::enumerate(&xml)
                    };
                    // 文本候选:元素 text 或融合回填的 ocr_text;先 exact
                    // 后 substring(仅 exact=false),多命中=歧义拒动——
                    // 点错比点不到更糟(tap 语义与 W2a 同原则)。
                    let matches: Vec<&som::El> = els
                        .iter()
                        .filter(|e| {
                            let cand = [Some(e.text.as_str()), e.ocr_text.as_deref()];
                            cand.iter().flatten().any(|c| {
                                if exact {
                                    *c == text
                                } else {
                                    c.contains(&text)
                                }
                            })
                        })
                        .collect();
                    // W5 ③ zero-hit: OCR-face candidates carry their
                    // conf (a near-threshold candidate tells the AI the
                    // text IS there but misread) plus an actionable
                    // hint — substring/quality-mode are the two escapes.
                    if matches.is_empty() {
                        let cands: Vec<String> = els
                            .iter()
                            .filter_map(|e| {
                                let t = if !e.text.is_empty() {
                                    e.text.clone()
                                } else {
                                    e.ocr_text.clone().unwrap_or_default()
                                };
                                if t.is_empty() {
                                    return None;
                                }
                                Some(match e.conf {
                                    Some(c) => format!("{t}(conf={c:.2})"),
                                    None => t,
                                })
                            })
                            .take(12)
                            .collect();
                        let mut msg = format!("no element with text {text:?} — visible: {cands:?}");
                        if ocr_on {
                            msg.push_str(
                                "; hint: no exact match — candidates shown with conf; \
                                 if target text visible in screenshot but missed here, \
                                 try exact:false (substring) or ocr_mode \"quality\"",
                            );
                        }
                        anyhow::bail!(msg);
                    }
                    anyhow::ensure!(
                        matches.len() == 1,
                        "text {text:?} ambiguous — {} matches: {:?}",
                        matches.len(),
                        matches
                            .iter()
                            .map(|e| (e.text.clone(), e.bounds))
                            .collect::<Vec<_>>()
                    );
                    let e = matches[0];
                    let [cx, cy] = e
                        .center
                        .or_else(|| e.bounds.map(|b| [(b[0] + b[2]) / 2, (b[1] + b[3]) / 2]))
                        .context("matched element has neither center nor bounds")?;
                    let a = s.tap(cx as f32, cy as f32)?;
                    let mut out = json!({"text": e.text, "ocr_text": e.ocr_text,
                              "ocr_only": e.ocr_only, "center": [cx, cy],
                              "ocr": ocr_on, "result": a});
                    // W5 ③: a hit whose OCR confidence sits below the
                    // watermark gets a degrade note — the tap may land
                    // on a misread position/text, so the next step is
                    // spelled out instead of discovered by trial.
                    if let Some(c) = e.conf {
                        if c < OCR_CONF_LOW {
                            out.as_object_mut().unwrap().insert(
                                "confidence_note".into(),
                                json!(format!(
                                    "low-confidence match (conf={c:.2}) — if the tap misses, \
                                     retry with ocr_mode \"quality\" or re-perceive; artistic \
                                     fonts degrade fast-mode accuracy"
                                )),
                            );
                        }
                    }
                    if let Some((ms, ok)) = stl {
                        out.as_object_mut()
                            .unwrap()
                            .insert("settle".into(), json!({"ms": ms, "settled": ok}));
                    }
                    Ok(out)
                }
                "set_text_index" => {
                    let i = num_arg(&args, "i").context("set_text_index needs i")? as usize;
                    let (els, _, _, src, _) = st.snap.as_ref().context(
                        "no element snapshot — call list_elements or describe_screen first",
                    )?;
                    check_snapshot(s, st.snap.as_ref().unwrap(), Some(i))?;
                    let e = els.get(i).with_context(|| {
                        format!(
                            "index {i} out of range — re-observe ({} cached from {src})",
                            els.len()
                        )
                    })?;
                    let [l, t, r, b] = e.bounds;
                    // tap the field first so ACTION_SET_TEXT lands on it
                    s.tap((l + r) as f32 / 2.0, (t + b) as f32 / 2.0)?;
                    s.set_text(
                        &str_arg(&args, "text").unwrap_or_default(),
                        args.get("clear").and_then(Value::as_bool).unwrap_or(true),
                    )?;
                    Ok(json!({"i": i, "ok": true}))
                }
                "screenshot" => {
                    let path = str_arg(&args, "path").map(PathBuf::from);
                    let (fmt, bytes) = s.screenshot(
                        path.as_deref(),
                        num_arg(&args, "quality").unwrap_or(80.0) as u8,
                        args.get("scale").and_then(Value::as_f64).map(|v| v as f32),
                    )?;
                    // File bypass preferred for stdio (§serve contract);
                    // base64 only when no path given.
                    Ok(json!({
                        "format": fmt,
                        "bytes": bytes.len(),
                        "path": path,
                        "b64": path.is_none().then(|| b64(&bytes)),
                    }))
                }
                "scroll" => {
                    let dir = match str_arg(&args, "dir").as_deref() {
                        Some("backward") | Some("back") => ScrollDir::Backward,
                        Some("to_end") | Some("toEnd") => ScrollDir::ToEnd,
                        Some("to_beginning") | Some("toBeginning") => ScrollDir::ToBeginning,
                        _ => ScrollDir::Forward,
                    };
                    let mut sel = selector_of(&args);
                    if sel == Selector::default() {
                        sel.scrollable = Some(true); // u2 d(scrollable=True) default
                    }
                    Ok(json!({"done": s.scroll(dir, sel)?}))
                }
                "app_start" => {
                    s.app_start(
                        &str_arg(&args, "pkg").context("app_start needs pkg")?,
                        str_arg(&args, "activity").as_deref(),
                    )?;
                    Ok(json!({"ok": true}))
                }
                "app_stop" => {
                    s.app_stop(&str_arg(&args, "pkg").context("app_stop needs pkg")?)?;
                    Ok(json!({"ok": true}))
                }
                "app_current" => {
                    let cur = s.app_current()?;
                    Ok(match cur {
                        Some((package, activity)) => {
                            json!({ "package": package, "activity": activity })
                        }
                        None => json!({}),
                    })
                }
                "app_install" => {
                    let path = str_arg(&args, "path").context("app_install needs path")?;
                    let bypass = args
                        .get("bypass_low_target_sdk")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    s.app_install(std::path::Path::new(&path), bypass)?;
                    Ok(json!({"ok": true}))
                }
                "app_uninstall" => {
                    s.app_uninstall(&str_arg(&args, "pkg").context("app_uninstall needs pkg")?)?;
                    Ok(json!({"ok": true}))
                }
                "app_clear" => {
                    s.app_clear(&str_arg(&args, "pkg").context("app_clear needs pkg")?)?;
                    Ok(json!({"ok": true}))
                }
                "usage_access_status" => {
                    let ack = s.usage_access()?;
                    Ok(serde_json::to_value(ack)?)
                }
                "usage_stats" => {
                    let (begin_ms, end_ms) = usage_window(&args)?;
                    let packages = parse_packages(&args)?;
                    let ack = s.usage_stats(begin_ms, end_ms, packages)?;
                    Ok(serde_json::to_value(ack)?)
                }
                "stream_start" => Ok(json!(s.stream_start(
                    args.get("fps").and_then(Value::as_u64).map(|v| v as u8),
                    args.get("scale").and_then(Value::as_f64).map(|v| v as f32),
                    args.get("quality").and_then(Value::as_u64).map(|v| v as u8),
                )?)),
                "stream_read" => {
                    let n = num_arg(&args, "n").unwrap_or(1.0) as u32;
                    let dir = str_arg(&args, "to_dir").map(PathBuf::from);
                    let frames = s.stream_read(n, dir.as_deref())?;
                    let out: Vec<Value> = frames
                        .iter()
                        .map(|f| {
                            json!({
                                "format": f.format, "w": f.w, "h": f.h,
                                "take_ns": f.take_ns, "enc_ns": f.enc_ns,
                                "dropped": f.dropped,
                                "b64": dir.is_none().then(|| b64(&f.data)),
                            })
                        })
                        .collect();
                    Ok(json!({"frames": out, "count": out.len()}))
                }
                "stream_stop" => Ok(json!(s.stream_stop()?)),
                "pinch_in" | "pinch_out" => {
                    let cx = num_arg(&args, "cx").context("pinch needs cx")? as f32;
                    let cy = num_arg(&args, "cy").context("pinch needs cy")? as f32;
                    let radius = num_arg(&args, "radius_px").unwrap_or(300.0) as f32;
                    let pct = (num_arg(&args, "percent").unwrap_or(50.0) / 100.0) as f32;
                    let dur = num_arg(&args, "duration_ms").unwrap_or(300.0) as u64;
                    let (r0, r1) = if name == "pinch_in" {
                        (radius, radius * (1.0 - pct))
                    } else {
                        (radius * (1.0 - pct), radius)
                    };
                    Ok(json!(s.pinch(cx, cy, r0, r1, dur)?))
                }
                "watch" => {
                    let ack = s.watch(
                        selector_of(&args),
                        &str_arg(&args, "action").unwrap_or_else(|| "click".into()),
                        num_arg(&args, "timeout_ms").unwrap_or(5000.0) as u64,
                    )?;
                    Ok(json!(ack))
                }
                "watch_arm" => {
                    let sel = selector_of(&args);
                    anyhow::ensure!(
                        sel.text.is_some()
                            || sel.id.is_some()
                            || sel.desc.is_some()
                            || sel.class.is_some()
                            || sel.scrollable.is_some()
                            || sel.pkg.is_some()
                            || sel.index.is_some(),
                        "watch_arm needs a non-empty selector (empty matches \
                         everything → instant spurious hit)"
                    );
                    // Pre-attach the media conn: the agent pushes WATCH_HIT
                    // onto the st.pending media socket — without it attached,
                    // a hit fired before the first watch_events call is
                    // silently dropped (§4.8/§4.9).
                    s.watch_attach()?;
                    let push = args.get("push").and_then(Value::as_bool).unwrap_or(false);
                    let action = str_arg(&args, "action").unwrap_or_else(|| "click".into());
                    let timeout_ms = num_arg(&args, "timeout_ms").map(|v| v as u64);
                    let ack = s.watch_arm(sel.clone(), &action, timeout_ms)?;
                    // gen tagged post-call — the arm itself may have
                    // healed a dead agent, and the id belongs to it.
                    st.armed.insert(
                        ack.watch_id,
                        ArmedRule {
                            push,
                            sel,
                            action,
                            timeout_ms,
                            gen: s.generation(),
                            dead_rearms: 0,
                        },
                    );
                    Ok(json!(ack))
                }
                "watch_disarm" => {
                    let id =
                        num_arg(&args, "watch_id").context("watch_disarm needs watch_id")? as u32;
                    // Forward only for ids st.armed in the tracked map — a
                    // stale/unknown id must not reach the agent: after a
                    // recovery the restarted agent re-allocated that id
                    // to a live watcher (t5 nit (a), stale-disarm hole).
                    if st.armed.remove(&id).is_some() {
                        Ok(json!({"disarmed": s.watch_disarm(id)?}))
                    } else {
                        Ok(json!({"disarmed": false}))
                    }
                }
                "watch_events" => {
                    // Demux leftovers first (non-push hits, frames,
                    // failed-push events) — pull is the degrade path.
                    if let Some(ev) = st.pending.pop_front() {
                        match ev {
                            MediaEvent::WatchHit(h) => {
                                st.armed.remove(&h.watch_id);
                                Ok(json!({"type": "watch_hit", "hit": h}))
                            }
                            MediaEvent::Frame(f) => Ok(json!({
                                "type": "frame", "w": f.w, "h": f.h,
                                "dropped": f.dropped,
                            })),
                            MediaEvent::Toast(t) => Ok(json!({"type": "toast", "toast": t})),
                            MediaEvent::WatchDead(d) => {
                                let mut p = serde_json::Map::from_iter([
                                    ("watch_id".into(), json!(d.watch_id)),
                                    ("waited_ms".into(), json!(d.waited_ms)),
                                    ("error".into(), json!(d.error)),
                                ]);
                                if st.armed.contains_key(&d.watch_id) {
                                    rearm_dead(s, st.armed, d.watch_id, &mut p);
                                }
                                Ok(json!({"type": "watch_dead",
                                          "dead": Value::Object(p)}))
                            }
                        }
                    } else {
                        match s
                            .watch_recv(num_arg(&args, "timeout_ms").map(|v| (v as u64).max(500)))
                        {
                            Ok(MediaEvent::WatchHit(h)) => {
                                st.armed.remove(&h.watch_id);
                                Ok(json!({"type": "watch_hit", "hit": h}))
                            }
                            Ok(MediaEvent::Frame(f)) => Ok(json!({
                                "type": "frame", "w": f.w, "h": f.h,
                                "dropped": f.dropped,
                            })),
                            Ok(MediaEvent::Toast(t)) => Ok(json!({"type": "toast", "toast": t})),
                            Ok(MediaEvent::WatchDead(d)) => {
                                let mut p = serde_json::Map::from_iter([
                                    ("watch_id".into(), json!(d.watch_id)),
                                    ("waited_ms".into(), json!(d.waited_ms)),
                                    ("error".into(), json!(d.error)),
                                ]);
                                if st.armed.contains_key(&d.watch_id) {
                                    rearm_dead(s, st.armed, d.watch_id, &mut p);
                                }
                                Ok(json!({"type": "watch_dead",
                                          "dead": Value::Object(p)}))
                            }
                            // No event yet is data, not failure — report it in the
                            // union so an armed-but-quiet watcher doesn't surface
                            // isError to the MCP client (real errors still do).
                            Err(pilotdroid_agent::AgentError::Timeout) => {
                                Ok(json!({"type": "timeout"}))
                            }
                            Err(e) => Err(e.into()),
                        }
                    }
                }
                "describe_screen" => {
                    let stl = settle_if_asked(&args, s)?;
                    let inject = |mut v: Value| -> Value {
                        if let Some((ms, ok)) = stl {
                            v["settle"] = json!({"ms": ms, "settled": ok});
                        }
                        v
                    };
                    let xml = s.dump()?;
                    // Same-dump st.snap fill: `i` in this output is directly
                    // consumable by tap_index — the guard then covers
                    // exactly describe→tap, not a second dump's drift.
                    fill_snap(s, &xml, st.snap, "describe_screen");
                    let ml = num_arg(&args, "max_label").map(|v| v as usize);
                    if args.get("ocr").and_then(Value::as_bool).unwrap_or(false) {
                        // OCR tier: screenshot → rapidocr sidecar →
                        // geometric fusion. 速态/质态双操作点(ledger §69):
                        // ocr_mode fast(默认,det480+nocls ~270ms级) /
                        // quality(默认 det ~1s级,menu 检出 +9pp)。
                        // 降级诚实:无 sidecar 绝不回退 tesseract 死引擎。
                        let mode = str_arg(&args, "ocr_mode").unwrap_or_else(|| "fast".into());
                        if st.ocr.is_none() {
                            *st.ocr = OcrSidecar::spawn();
                        }
                        let Some(sc) = st.ocr.as_mut() else {
                            let mut v = som::describe(&xml, ml);
                            v["ocr"] = json!({
                                "available": false,
                                "hint": "rapidocr sidecar unavailable — install python3 + pip install pilotdroid[ocr] to enable ocr:true",
                            });
                            return Ok(inject(v));
                        };
                        let tmp = std::env::temp_dir()
                            .join(format!("pilotdroid-ocr-{}.jpg", std::process::id()));
                        let (_f, _b) = s.screenshot(Some(&tmp), 95, Some(1.0))?;
                        let (blocks, lat) = sc.scan(&tmp, &mode)?;
                        let els = som::fused_elements(&xml, &blocks);
                        // W5 ③: when over 30% of the OCR-fused elements
                        // sit below the confidence watermark the whole
                        // perception is suspect — one top-level note
                        // beats per-element guesswork. ≤30% stays silent
                        // (token 税原则:正确路径不加注).
                        let total = els.iter().filter(|e| e.conf.is_some()).count();
                        let low = els
                            .iter()
                            .filter(|e| e.conf.is_some_and(|c| c < OCR_CONF_LOW))
                            .count();
                        let mut v = som::describe_fused(&els, ml);
                        if total > 0 && low * 10 > total * 3 {
                            v["ocr_quality_note"] = json!(format!(
                                "{low}/{total} OCR elements below conf {OCR_CONF_LOW} — \
                                 fast mode degrades on artistic fonts; retry with \
                                 ocr_mode \"quality\" or re-perceive"
                            ));
                        }
                        v["ocr"] = json!({"available": true, "engine": "rapidocr",
                                          "mode": mode, "latency_ms": lat});
                        Ok(inject(v))
                    } else {
                        Ok(inject(som::describe(&xml, ml)))
                    }
                }
                "screenshot_annotated" => {
                    let quality = num_arg(&args, "quality").unwrap_or(80.0) as u8;
                    let path = str_arg(&args, "path").map(PathBuf::from);
                    let xml = s.dump()?;
                    fill_snap(s, &xml, st.snap, "screenshot_annotated");
                    // scale fixed at 1.0 — bounds are display px (same
                    // contract as compat/som.py).
                    let (_fmt, jpeg) = s.screenshot(None, quality, Some(1.0))?;
                    // ocr:true——同一截图过 sidecar 融合,图上 OCR
                    // 合成元素反色标签,编号空间与 elements 一致。
                    let ocr_on = args.get("ocr").and_then(Value::as_bool).unwrap_or(false);
                    let mut ocr_meta = json!({"enabled": false});
                    let (data, desc) = if ocr_on {
                        if st.ocr.is_none() {
                            *st.ocr = OcrSidecar::spawn();
                        }
                        if let Some(sc) = st.ocr.as_mut() {
                            let tmp = std::env::temp_dir()
                                .join(format!("pilotdroid-ocr-{}.jpg", std::process::id()));
                            std::fs::write(&tmp, &jpeg)?;
                            let mode = str_arg(&args, "ocr_mode").unwrap_or_else(|| "fast".into());
                            let (blocks, lat) = sc.scan(&tmp, &mode)?;
                            ocr_meta = json!({"enabled": true, "engine": "rapidocr",
                                              "mode": mode, "latency_ms": lat});
                            (
                                som::annotate_ocr(&jpeg, &xml, &blocks, quality)?,
                                som::describe_ocr(&xml, None, &blocks),
                            )
                        } else {
                            ocr_meta = json!({"enabled": false, "available": false,
                                "hint": "rapidocr sidecar unavailable — install python3 + pip install pilotdroid[ocr]"});
                            (
                                som::annotate(&jpeg, &xml, quality)?,
                                som::describe(&xml, None),
                            )
                        }
                    } else {
                        (
                            som::annotate(&jpeg, &xml, quality)?,
                            som::describe(&xml, None),
                        )
                    };
                    if let Some(p) = &path {
                        std::fs::write(p, &data)
                            .with_context(|| format!("write {}", p.display()))?;
                    }
                    // Same-dump elements (id = image label space, i =
                    // tap_index space) so a labelled box on the image
                    // resolves straight to an action index — no second
                    // describe needed and no id-vs-i footgun.
                    Ok(json!({
                        "format": "jpeg", "bytes": data.len(), "path": path,
                        "b64": path.is_none().then(|| b64(&data)),
                        "elements": desc["elements"].clone(),
                        "ocr": ocr_meta,
                    }))
                }
                "verify_after" => {
                    // Post-action closed-loop check (no u2 equivalent):
                    // run one op → settle → assert on a fresh dump.
                    let action = args.get("action").context("verify_after needs action")?;
                    let tool = action
                        .get("tool")
                        .and_then(Value::as_str)
                        .context("action.tool required")?;
                    anyhow::ensure!(
                        VERIFY_OPS.contains(&tool),
                        "verify_after action must be a side-effect op, got '{tool}'"
                    );
                    let aargs = action.get("args").cloned().unwrap_or_else(|| json!({}));
                    let settle = num_arg(&args, "settle_ms").unwrap_or(500.0) as u64;
                    let before_sig = s.layout_signature().ok();
                    let (v2, dead2) = call_tool(s, Value::Null, tool, aargs, st);
                    if dead2 {
                        return Err(pilotdroid_agent::AgentError::Io(std::io::Error::new(
                            std::io::ErrorKind::BrokenPipe,
                            "verify_after action lost the control conn",
                        ))
                        .into());
                    }
                    let a_ok = !v2
                        .pointer("/result/isError")
                        .and_then(Value::as_bool)
                        .unwrap_or(true);
                    let a_detail = v2
                        .pointer("/result/content/0/text")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    std::thread::sleep(Duration::from_millis(settle));
                    let expect = args.get("expect").context("verify_after needs expect")?;
                    let mut checks = Vec::new();
                    // W5 ①: failing text-ish checks carry actual vs
                    // expected context extracted from ONE lazily-taken
                    // fresh dump shared across all failing checks —
                    // failure path only, a passing verify never pays
                    // the extra dump (零成本原则).
                    let mut texts_cache: Option<Vec<String>> = None;
                    if let Some(sel_v) = expect.get("exists") {
                        let found = s.exists(selector_of(sel_v))?;
                        let mut c = json!({"kind":"exists","pass":found,"found":found});
                        if !found {
                            let texts = shared_texts(s, &mut texts_cache);
                            augment_text_diff(
                                &mut c,
                                sel_v.clone(),
                                sel_v.get("text").and_then(Value::as_str),
                                &texts,
                            );
                        }
                        checks.push(c);
                    }
                    if let Some(sel_v) = expect.get("absent") {
                        let found = s.exists(selector_of(sel_v))?;
                        let mut c = json!({"kind":"absent","pass":!found,"found":found});
                        if found {
                            let texts = shared_texts(s, &mut texts_cache);
                            augment_text_diff(
                                &mut c,
                                sel_v.clone(),
                                sel_v.get("text").and_then(Value::as_str),
                                &texts,
                            );
                        }
                        checks.push(c);
                    }
                    if let Some(t) = expect.get("text").and_then(Value::as_str) {
                        let sel = Selector {
                            text: Some(t.to_string()),
                            ..Default::default()
                        };
                        let found = s.exists(sel)?;
                        let mut c = json!({"kind":"text","pass":found,"found":found});
                        if !found {
                            let texts = shared_texts(s, &mut texts_cache);
                            augment_text_diff(&mut c, json!(t), Some(t), &texts);
                        }
                        checks.push(c);
                    }
                    if let Some(want) = expect.get("layout_changed").and_then(Value::as_bool) {
                        let pass = match (before_sig, s.layout_signature().ok()) {
                            (Some(a), Some(b)) => (a != b) == want,
                            _ => false,
                        };
                        checks.push(json!({"kind":"layout_changed","pass":pass,"want":want}));
                    }
                    // Widget-state predicate ("tap ok≠effect" layer): a
                    // state check needs the widget AFTER the action —
                    // match fields select the element in a fresh
                    // list_elements, the remaining keys are asserted
                    // booleans. `expect.state` =
                    //   {"match":{"text"|"desc"|"class"|"i":…},
                    //    "checked":bool,"selected":bool,
                    //    "enabled":bool,"focused":bool}
                    // text/desc match is substring; class is the simple
                    // name. Any state key may be true or false — a
                    // checkbox toggle verifies both ways (B4 gap).
                    // `match.i` resolves in the INTERACTIVE index space —
                    // the same numbering list_elements returns (its
                    // interactive_only default), i.e. the same space
                    // tap_index/set_text_index consume; derived locally
                    // from one dump via
                    // the same filter the facade applies. Given with
                    // other keys it ANDs: the element at i must also
                    // satisfy text/desc/class (i never short-circuits).
                    // text/desc/class alone search the FULL tree — a
                    // disabled/non-interactive node is a legitimate
                    // state-predicate target and text match carries no
                    // numbering ambiguity.
                    if let Some(st) = expect.get("state") {
                        let els = s.list_elements(false)?.elements;
                        let m = st.get("match").cloned().unwrap_or_else(|| json!({}));
                        let mi = m.get("i").and_then(Value::as_u64).map(|v| v as usize);
                        let t = str_arg(&m, "text");
                        let d = str_arg(&m, "desc");
                        let c = str_arg(&m, "class");
                        anyhow::ensure!(
                            mi.is_some() || t.is_some() || d.is_some() || c.is_some(),
                            "expect.state.match has no selector keys — need one of \
                             text|desc|class|i (empty match selects nothing)"
                        );
                        let keys = |e: &ElemInfo| {
                            t.as_ref().map_or(true, |v| e.text.contains(v))
                                && d.as_ref().map_or(true, |v| e.desc.contains(v))
                                && c.as_ref().map_or(true, |v| e.class == *v)
                        };
                        let found = if let Some(i) = mi {
                            els.iter()
                                .filter(|e| e.is_interactive())
                                .enumerate()
                                .find(|(idx, e)| *idx == i && keys(e))
                                .map(|(_, e)| e)
                        } else {
                            els.iter()
                                .find(|e| (t.is_some() || d.is_some() || c.is_some()) && keys(e))
                        };
                        let mut mismatched = serde_json::Map::new();
                        let mut pass = found.is_some();
                        if let Some(e) = found {
                            for k in ["checked", "selected", "enabled", "focused"] {
                                let Some(want) = st.get(k).and_then(Value::as_bool) else {
                                    continue;
                                };
                                let got = match k {
                                    "checked" => e.checked,
                                    "selected" => e.selected,
                                    "enabled" => e.enabled,
                                    _ => e.focused,
                                };
                                if got != want {
                                    mismatched.insert(k.into(), json!({"want":want,"got":got}));
                                    pass = false;
                                }
                            }
                        }
                        let mut check = json!({
                            "kind": "state", "pass": pass,
                            "found": found.is_some(),
                            "mismatched": Value::Object(mismatched),
                        });
                        // W5 ①: found=false 时给出 near_candidates —
                        // 同一 list_elements 中满足部分 match 键(或占据
                        // match.i 槽位但其余键不合)的前 2 个元素摘要。
                        // AI 借此分辨「选择器写错」(有近邻)与「元素真
                        // 不在」(空数组——空本身即诊断)。
                        if found.is_none() {
                            let mut cands: Vec<Value> = Vec::new();
                            let mut ord = 0usize;
                            for e in &els {
                                let inter = e.is_interactive();
                                let pos_hit = inter && mi == Some(ord);
                                if inter {
                                    ord += 1;
                                }
                                let key_hits: Vec<bool> = [
                                    t.as_ref().map(|v| e.text.contains(v)),
                                    d.as_ref().map(|v| e.desc.contains(v)),
                                    c.as_ref().map(|v| e.class == *v),
                                ]
                                .into_iter()
                                .flatten()
                                .collect();
                                let keys_all = key_hits.iter().all(|h| *h);
                                let full = keys_all && (mi.is_none() || pos_hit);
                                let any_hit = pos_hit || key_hits.iter().any(|h| *h);
                                if !full && any_hit {
                                    cands.push(json!({
                                        "text": e.text, "class": e.class,
                                        "bounds": e.bounds,
                                    }));
                                    if cands.len() == 2 {
                                        break;
                                    }
                                }
                            }
                            check
                                .as_object_mut()
                                .unwrap()
                                .insert("near_candidates".into(), json!(cands));
                        }
                        checks.push(check);
                    }
                    anyhow::ensure!(!checks.is_empty(), "expect had no recognized check");
                    let pass = a_ok && checks.iter().all(|c| c["pass"] == true);
                    Ok(json!({
                        "action": {"tool": tool, "ok": a_ok, "detail": a_detail},
                        "settle_ms": settle,
                        "checks": checks,
                        "pass": pass,
                    }))
                }
                "batch" => {
                    let ops: Vec<BatchOp> = serde_json::from_value(
                        args.get("ops").cloned().unwrap_or_else(|| json!([])),
                    )?;
                    Ok(json!(s.batch(ops)?))
                }
                other => anyhow::bail!("unknown tool: {other}"),
            }
        })();
    match r {
        Ok(v) => (tool_ok(id, v), false),
        Err(e) => {
            let dead = is_dead_conn(&e);
            (tool_err(id, e), dead)
        }
    }
}

/// Lazily-taken visible-text extraction shared across a verify_after's
/// failing text-ish checks — one dump per verify at most, failure
/// path only (W5 ①). A failed dump degrades to an empty list rather
/// than failing the verify itself.
fn shared_texts<T: AdbTransport>(
    s: &mut Session<T>,
    cache: &mut Option<Vec<String>>,
) -> Vec<String> {
    if cache.is_none() {
        *cache = Some(s.dump().map(|x| visible_texts(&x)).unwrap_or_default());
    }
    cache.as_ref().cloned().unwrap_or_default()
}

/// verify_after failure diff (W5 ①): visible texts from ONE fresh
/// dump — deduped, per-item ≤40 chars (…-truncated), total ≤400
/// chars. Token-capped because the list rides every failing
/// text-ish check; happy-path verifies never pay for it.
fn visible_texts(xml: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut total = 0usize;
    for e in som::enumerate(xml) {
        if e.text.is_empty() || out.contains(&e.text) {
            continue;
        }
        let mut t = e.text.clone();
        if t.chars().count() > 40 {
            t = t.chars().take(39).collect::<String>() + "…";
        }
        let n = t.chars().count();
        if total + n > 400 {
            break;
        }
        total += n;
        out.push(t);
    }
    out
}

/// W5 ①: augment a FAILING exists/absent/text check with the expected
/// value, the actual visible texts, and `near_miss` when one actual is
/// a substring-sibling of the expectation — the most common failure
/// shape is a subtly-miswritten text, which a bare `pass:false` can't
/// tell apart from a wrong screen. pass=true never carries these.
/// W5-extension (§98): partial-injection actionable note. Input events can
/// be silently dropped by the system input dispatcher while a window
/// transition/animation is in flight — reproduced cross-OEM (Huawei ~10%
/// at tight transition, Xiaomi ~2% at real-task cadence), on BOTH the im
/// and uia channels, i.e. not a pilotdroid channel defect. When the agent
/// reports fewer injected events than the gesture needed, tell the caller
/// why and what to do — pass path stays byte-identical (zero token tax).
fn augment_injection_note(a: &mut Value, expected_events: i64) {
    let ev = a
        .get("events")
        .and_then(Value::as_i64)
        .unwrap_or(expected_events);
    let ok = a.get("ok").and_then(Value::as_bool).unwrap_or(true);
    if ev < expected_events || !ok {
        if let Value::Object(ref mut m) = *a {
            m.insert(
                "injection_note".into(),
                Value::String(format!(
                    "partial injection: {ev}/{expected_events} events delivered —                      input events can be silently dropped while a window transition                      or animation is in flight (system input dispatcher, cross-OEM).                      Retry after the page settles; if it persists, re-observe with                      describe_screen and re-target."
                )),
            );
        }
    }
}

/// Levenshtein over chars (not bytes) — candidates are short UI labels,
/// so the O(n*m) cost is trivial; used only on the failure path.
fn edit_distance_chars(a: &str, b: &str) -> usize {
    let av: Vec<char> = a.chars().collect();
    let bv: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=bv.len()).collect();
    for (i, ca) in av.iter().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in bv.iter().enumerate() {
            let cost = if ca == cb { 0 } else { 1 };
            cur.push((prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1));
        }
        prev = cur;
    }
    prev[bv.len()]
}

fn augment_text_diff(
    check: &mut Value,
    expected: Value,
    expected_text: Option<&str>,
    texts: &[String],
) {
    let Some(o) = check.as_object_mut() else {
        return;
    };
    o.insert("expected".into(), expected);
    o.insert("actual_texts".into(), json!(texts));
    if let Some(want) = expected_text {
        if want.is_empty() {
            return;
        }
        // nit 收编(§挂账):文档序首个子串兄弟 → 相似度最优。
        // 实证案例:「WLAN」与「更多 WLAN 设置」同为子串兄弟时前者先中,
        // 但后者信息量大且编辑距离更近场景占优——相似度最优让 AI 拿到
        // 最可能的本意候选,tie 保持文档序稳定。
        let best = texts
            .iter()
            .filter(|a| a.as_str() != want && (a.contains(want) || want.contains(a.as_str())))
            .min_by_key(|a| {
                // 方向优先:超集包含(候选完整含目标,如「更多 WLAN 设置」
                // 含「WLAN 设置」)优先于碎片包含(候选只是目标片段)——
                // 前者更可能是本意目标带装饰文本;同级再比编辑距离。
                // WLAN 实证案例两级皆 tie-break 出正确解:direction 0 vs 1。
                let fragment = usize::from(!a.contains(want));
                (fragment, edit_distance_chars(a, want))
            });
        if let Some(hit) = best {
            o.insert("near_miss".into(), json!(hit));
        } else {
            // 二级兜底(§105 登记缺口收编):非互含近距变体——MIUI「显示与亮度」
            // vs 目标「显示和亮度」dist1 无互含静默实证。互含兄弟是强信号优先,
            // 穷尽后才扫近距变体:dist≤2 且归一化比率≤0.4 双闸(防短串噪声——
            // 2 字符串 dist1 已是 50% 差异),最优距离者入选,tie 文档序。
            let near = texts
                .iter()
                .filter(|a| a.as_str() != want)
                .filter_map(|a| {
                    let d = edit_distance_chars(a, want);
                    let len = a.chars().count().max(want.chars().count()).max(1);
                    (d <= 2 && d * 5 <= len * 2).then_some((d, a))
                })
                .min_by_key(|(d, _)| *d)
                .map(|(_, a)| a);
            if let Some(hit) = near {
                o.insert("near_miss".into(), json!(hit));
            }
        }
    }
}

/// usage_stats packages arg — explicit type contract: a mistyped `packages`
/// (string instead of array, or non-string elements) must not silently
/// degrade to "no filter" and dump every package's usage. Wrong-shape input
/// is an error, not a wider query.
fn parse_packages(args: &Value) -> Result<Option<Vec<String>>> {
    match args.get("packages") {
        None => Ok(None),
        Some(Value::Array(a)) => Ok(Some(
            a.iter()
                .map(|v| {
                    v.as_str()
                        .map(str::to_string)
                        .context("packages elements must be package-name strings")
                })
                .collect::<Result<Vec<_>>>()?,
        )),
        Some(_) => anyhow::bail!("packages must be an array of package-name strings"),
    }
}

/// Resolve the usage_stats time window: explicit begin/end wins, else
/// `days` lookback ending now. Pinned semantics: end must exceed begin;
/// days clamped 1..=30 — a wider window only deepens the retention-truncation
/// lie (OEMs keep ~5-10 daily files), so refuse it honestly.
fn usage_window(args: &Value) -> anyhow::Result<(i64, i64)> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let (begin_ms, end_ms) = match (
        args.get("begin_ms").and_then(Value::as_i64),
        args.get("end_ms").and_then(Value::as_i64),
    ) {
        (Some(b), Some(e)) => (b, e),
        (None, None) => {
            let days = args.get("days").and_then(Value::as_i64).unwrap_or(7);
            if !(1..=30).contains(&days) {
                anyhow::bail!(
                    "days must be 1..=30, got {days} — wider windows outrun usagestats retention and only deepen partial-coverage misreads"
                );
            }
            (now - days * 86_400_000, now)
        }
        _ => anyhow::bail!("begin_ms and end_ms must be given together"),
    };
    if end_ms <= begin_ms {
        anyhow::bail!("end_ms ({end_ms}) must exceed begin_ms ({begin_ms})");
    }
    Ok((begin_ms, end_ms))
}

// ---- tool catalogue ----------------------------------------------------------

fn prop(t: &str, d: &str) -> Value {
    json!({"type": t, "description": d})
}

fn schema(props: &[(&str, Value)], required: &[&str]) -> Value {
    let mut m = Map::new();
    for (k, v) in props {
        m.insert(k.to_string(), v.clone());
    }
    json!({"type":"object","properties":m,"required":required})
}

fn tools() -> Value {
    let xy = schema(
        &[("x", prop("number", "x px")), ("y", prop("number", "y px"))],
        &["x", "y"],
    );
    let sel = json!({"type":"object","properties":{
        "text": prop("string","exact text"), "id": prop("string","resource-id"),
        "desc": prop("string","content-desc"), "className": prop("string","class FQN or simple name"),
        "scrollable": prop("boolean","scrollable attr"), "index": prop("integer","nth match"),
        "packageName": prop("string","owning package, exact"),
    }});
    json!([
        {"name":"list_devices","description":"list adb devices [{serial,state}] + the session's current target — device-free (no connection needed). Pair with select_device to switch phones mid-session","inputSchema":schema(&[], &[])},
        {"name":"select_device","description":"rebind this session to another device {serial} mid-process — tears down the current connection and INVALIDATES all per-device state (element snapshots/indexes, armed watchers, buffered events); re-observe with describe_screen/list_elements before any tap_index. On connect failure the session stays on the previous device. A mid-stream switch kills the stream","inputSchema":schema(
            &[("serial",prop("string","adb serial from list_devices"))],
            &["serial"],
        )},
        {"name":"push","description":"push a HOST-local file to the current device {local,remote} — goes through the adb sync binary frame protocol, no shell involved (injection-free by construction); supports unicode/space/Chinese paths (NUL/control chars rejected as frame-integrity/log-safety hazards). Pure-adb: works without the on-device agent. Failure semantics: unreadable/missing local file or adb-layer errors surface verbatim as isError, never wrapped as success. Returns {ok,bytes,local,remote,serial}","inputSchema":schema(
            &[("local",prop("string","host-local source file path")),("remote",prop("string","device destination path"))],
            &["local","remote"],
        )},
        {"name":"pull","description":"pull a file from the current device to the host {remote,local} — adb sync binary protocol, no shell involved; supports unicode/space/Chinese paths. Pure-adb: works without the on-device agent. adb semantics for `local`: an EXISTING DIRECTORY receives the file under the remote basename inside it; any other path is the destination file. Failure semantics: missing/unreadable remote surfaces the adb-layer error verbatim as isError. Returns {ok,bytes,remote,local,serial}","inputSchema":schema(
            &[("remote",prop("string","device source file path")),("local",prop("string","host-local destination path (file, or existing directory for adb basename semantics)"))],
            &["remote","local"],
        )},
        {"name":"tap","description":"tap (x,y) — INJECT MotionEvent down/up","inputSchema":xy},
        {"name":"long_click","description":"long press (x,y,duration_ms)","inputSchema":schema(
            &[("x",prop("number","x")),("y",prop("number","y")),("duration_ms",prop("integer","hold ms, default 500"))],
            &["x","y"])},
        {"name":"pinch_in","description":"two-finger pinch-in (zoom out) centered at (cx,cy); percent = % of radius travelled (CAP_MULTI_PTR)","inputSchema":schema(
            &[("cx",prop("number","center x px")),("cy",prop("number","center y px")),("radius_px",prop("number","start radius, default 300")),("percent",prop("number","0-100, default 50")),("duration_ms",prop("integer","default 300"))],
            &["cx","cy"])},
        {"name":"pinch_out","description":"two-finger pinch-out (zoom in) centered at (cx,cy); same args as pinch_in (CAP_MULTI_PTR)","inputSchema":schema(
            &[("cx",prop("number","center x px")),("cy",prop("number","center y px")),("radius_px",prop("number","start radius, default 300")),("percent",prop("number","0-100, default 50")),("duration_ms",prop("integer","default 300"))],
            &["cx","cy"])},
        {"name":"swipe","description":"swipe (x1,y1)→(x2,y2) over duration_ms","inputSchema":schema(
            &[("x1",prop("number","")),("y1",prop("number","")),("x2",prop("number","")),("y2",prop("number","")),("duration_ms",prop("integer","default 300"))],
            &["x1","y1","x2","y2"])},
        {"name":"swipe_points","description":"polyline swipe through waypoints (u2 swipe_points parity) — points as [[x,y],...] or [{x,y},...], constant-velocity along the path over duration_ms. Host-side interpolation, same wire as swipe","inputSchema":schema(
            &[("points",prop("array","[[x,y],...] >= 2 waypoints")),("duration_ms",prop("integer","default 300"))],
            &["points"])},
        {"name":"long_press_drag","description":"long-press at (x1,y1) for hold_ms then drag to (x2,y2) over drag_ms as ONE continuous gesture — trips the receiver long-press detector (multi-select / reorder / drag-drop). Host-side composition over the same inject wire as swipe_points","inputSchema":schema(
            &[("x1",prop("number","")),("y1",prop("number","")),("x2",prop("number","")),("y2",prop("number","")),("hold_ms",prop("integer","long-press hold, default 600")),("drag_ms",prop("integer","drag phase, default 400"))],
            &["x1","y1","x2","y2"])},
        {"name":"press","description":"inject KeyEvent by android keycode (back=4, home=3, recent=187)","inputSchema":schema(
            &[("keycode",prop("integer","KEYCODE_*")),("meta",prop("integer","metaState"))],&["keycode"])},
        {"name":"set_text","description":"ACTION_SET_TEXT on focused node","inputSchema":schema(
            &[("text",prop("string","")),("clear",prop("boolean","clear first, default true"))],&["text"])},
        {"name":"exists","description":"selector exists? — device-side UiAutomation tree","inputSchema":sel.clone()},
        {"name":"query","description":"selector → {found,node{text,id,desc,bounds,class,...}}","inputSchema":sel.clone()},
        {"name":"watch","description":"device-side selector→action watch loop (CAP_WATCH, docs/02 §4.9) — blocks this session until the selector is matched+acted or timeout_ms","inputSchema":json!({
            "type":"object","allOf":[sel.clone()],"properties":{"action":prop("string","default click"),"timeout_ms":prop("integer","default 5000")}})},
        {"name":"watch_arm","description":"async watcher (CAP_WATCH_ASYNC, §4.9): returns {armed,watch_id} immediately; hits arrive on the media channel — read via watch_events, or push=true to get a notifications/pilotdroid/watch_hit notification between responses (hits interleaved into an active frame stream are still pushed via the session stash; client disconnect auto-disarms; session recovery re-arms rules automatically — see notifications/pilotdroid/session_recovered; an abnormal watcher death surfaces as notifications/pilotdroid/watch_dead and is re-armed bounded). Control ops stay unblocked while armed","inputSchema":json!({
            "type":"object","allOf":[sel.clone()],"properties":{"action":prop("string","default click"),"timeout_ms":prop("integer","auto-disarm deadline, optional"),"push":prop("boolean","emit MCP notification on hit instead of pull-only, default false")}})},
        {"name":"watch_disarm","description":"cancel an armed watcher by watch_id → {disarmed}; a fired (one-shot) watcher is already removed, so disarming it returns {disarmed:false} — not an error","inputSchema":schema(
            &[("watch_id",prop("integer","from watch_arm"))],&["watch_id"])},
        {"name":"watch_events","description":"read next media-channel event → {type:'watch_hit',hit:{watch_id,matched,waited_ms,action_ok,node}} or {type:'toast',...} or {type:'watch_dead',dead:{watch_id,error,...}} (agent ≥0.7.4 abnormal watcher death — serve auto re-arms bounded) or {type:'frame',...} when a stream is also active; no event within the deadline → {type:'timeout'} (normal result, not an error)","inputSchema":schema(&[("timeout_ms",prop("integer","default 5000, min 500"))],&[])},
        {"name":"wait_for","description":"selector + timeout_ms → device-side poll (BATCH wait_until)","inputSchema":json!({
            "type":"object","allOf":[sel.clone()],"properties":{"timeout_ms":prop("integer","default 5000")}})},
        {"name":"dump","description":"UI hierarchy XML","inputSchema":schema(&[],&[])},
        {"name":"list_elements","description":"flattened indexed element list [{i,text,desc,class,bounds,clickable,editable,scrollable}] + widget state flags emitted non-default only (checked/selected/focused:true, enabled:false) — agent observation surface; interactive_only (default true) keeps clickable/editable/scrollable nodes","inputSchema":schema(
            &[("interactive_only",prop("boolean","filter to interactive nodes, default true"))],&[])},
        {"name":"tap_index","description":"tap element i from the latest element snapshot — refreshed by list_elements/describe_screen/screenshot_annotated (bounds center); fails with 'snapshot stale' if layout/pkg drifted — the error names the diff type (pkg/layout/element), the target element's last-known state, and the re-observe recipe","inputSchema":schema(
            &[("i",prop("integer","element index"))],&["i"])},
        {"name":"tap_text","description":"tap element by visible text in ONE atomic perceive→match→tap cycle — no snapshot needed, no cross-call TOCTOU. exact(default true)=full-string match else substring; ocr:true scans via rapidocr sidecar so ocr_only elements (game/canvas text, i:None in tap_index space) become tappable. Ambiguous or zero matches fail with the candidate/visible text list (ocr:true dresses candidates with conf and appends an exact:false/quality-mode hint); an ocr hit below conf 0.85 carries confidence_note","inputSchema":schema(
            &[("text",prop("string","visible text to tap")),("exact",prop("boolean","default true")),("ocr",prop("boolean","scan with rapidocr sidecar, default false")),("ocr_mode",prop("string","fast|quality, default fast")),("settle",prop("boolean","pre-perception quiescence gate, default false — poll screenshot hash until the screen is static (two identical frames) before capturing; use after cold-start/transitions, ~150ms when already static, up to settle_budget_ms while animating")),("settle_budget_ms",prop("integer","settle poll budget, default 2000"))],
            &["text"])},
        {"name":"set_text_index","description":"focus element i (tap) then ACTION_SET_TEXT; same snapshot-stale guard as tap_index","inputSchema":schema(
            &[("i",prop("integer","element index")),("text",prop("string","")),("clear",prop("boolean","default true"))],
            &["i","text"])},
        {"name":"screenshot","description":"JPEG capture; path = file bypass (preferred), else base64","inputSchema":schema(
            &[("path",prop("string","output file")),("quality",prop("integer","1-100, default 80")),("scale",prop("number","(0,1] downscale"))],&[])},
        {"name":"scroll","description":"scroll inside a (scrollable) node; dir: forward|backward|to_end|to_beginning","inputSchema":json!({
            "type":"object","allOf":[sel.clone()],"properties":{"dir":prop("string","default forward")}})},
        {"name":"app_start","description":"launch app: monkey -p pkg or am start -n pkg/activity","inputSchema":schema(
            &[("pkg",prop("string","")),("activity",prop("string","optional activity"))],&["pkg"])},
        {"name":"app_stop","description":"am force-stop pkg","inputSchema":schema(&[("pkg",prop("string",""))],&["pkg"])},
        {"name":"app_install","description":"install a HOST-side apk file onto the device (push + pm install; DEVICE-MUTATING: adds a package). Large apks block for the push duration. MIUI-family ROMs gate shell installs behind a 10s interactive confirm dialog — the install BLOCKS until the dialog resolves (confirm it via a separate channel: dump+tap 「继续安装」); pm failure text surfaces verbatim. bypass_low_target_sdk=true adds -r -t --bypass-low-target-sdk-block for pre-23-targetSdk test fixtures (opt-in, off by default)","inputSchema":schema(
            &[("path",prop("string","host-local apk path")),("bypass_low_target_sdk",prop("boolean","default false — opt-in low-targetSdk bypass for test fixtures"))],&["path"])},
        {"name":"app_uninstall","description":"pm uninstall pkg (DEVICE-MUTATING: removes the package and its data)","inputSchema":schema(&[("pkg",prop("string",""))],&["pkg"])},
        {"name":"app_clear","description":"pm clear pkg (DEVICE-MUTATING: wipes the app's data, keeps the package) — test-fixture reset","inputSchema":schema(&[("pkg",prop("string",""))],&["pkg"])},
        {"name":"app_current","description":"{package,activity} of the focused window","inputSchema":schema(&[],&[])},
        {"name":"usage_access_status","description":"probe whether app-usage statistics (UsageStatsManager) are reachable on this device — diagnostics surface, NOT automation. Returns {available,source,detail}. Visibility is per-user (user 0): work profiles / MIUI Second Space are invisible","inputSchema":schema(&[],&[])},
        {"name":"usage_stats","description":"read per-app usage statistics (PRIVACY-SENSITIVE: foreground/visible time, launch counts, last-used timestamps) aggregated per day over a time window — diagnostics surface, NOT automation. Source is the device UsageStatsManager (shell identity); buckets align to the device lazy-rollover clock, not midnight. `partial:true` means upstream retention truncated the window — absence of a day must NOT be read as non-use. Per-user (user 0) visibility only. visible_ms/launch_count are -1 when unreadable on this API level","inputSchema":schema(
            &[("days",prop("integer","lookback window in days, 1-30, default 7 — ignored when begin_ms/end_ms are given")),
              ("begin_ms",prop("integer","window start, epoch ms (with end_ms, overrides days)")),
              ("end_ms",prop("integer","window end, epoch ms")),
              ("packages",prop("array","optional package-name filter, exact strings"))],&[])},
        {"name":"stream_start","description":"start media-channel JPEG frame stream (§4.8)","inputSchema":schema(
            &[("fps",prop("integer","default 5")),("scale",prop("number","default 0.5")),("quality",prop("integer","default 70"))],&[])},
        {"name":"stream_read","description":"read n frames (default 1); to_dir = file bypass","inputSchema":schema(
            &[("n",prop("integer","default 1")),("to_dir",prop("string","write frame_{seq}.jpg here"))],&[])},
        {"name":"stream_stop","description":"stop stream; returns {frames_sent,dropped}","inputSchema":schema(&[],&[])},
        {"name":"describe_screen","description":"SoM-lite perception: a11y tree → token-budget map — dense element ids (document order) ↔ bounds center ↔ label/rid/simple-class/flags C=clickable K=checked S=selected F=focused D=disabled. Each element also carries `i` = the list_elements/tap_index/set_text_index/verify_after.match.i interactive index — feed it straight to tap_index: this call refreshes the index snapshot from the SAME dump, so describe→tap_index is atomic (stale-guarded). Element `id`/`#n` is SoM space (tap by center only), `i` is tap space. ocr:true adds rapidocr fusion (python sidecar, `pip install pilotdroid[ocr]` — degrades to normal output + honest hint when absent, no tesseract fallback): canvas/image text becomes ocr_only elements tappable by center (no stale-guard, re-perceive after action). ocr_mode fast(default ~270ms)/quality(+9pp menu recall ~1s); when over 30% of OCR elements fall below conf 0.85 a top-level ocr_quality_note advises quality mode. Same numbering space as screenshot_annotated and compat/som.py","inputSchema":schema(
            &[("max_label",prop("integer","label char cap, default 28")),("ocr",prop("boolean","OCR text fusion tier, needs python3 + pip install pilotdroid[ocr], default false")),("ocr_mode",prop("string","fast (default, ~270ms) | quality (+9pp menu recall, ~1s)")),("settle",prop("boolean","pre-perception quiescence gate, default false — poll screenshot hash until the screen is static (two identical frames) before capturing; use after cold-start/transitions, ~150ms when already static, up to settle_budget_ms while animating")),("settle_budget_ms",prop("integer","settle poll budget, default 2000"))],&[])},
        {"name":"screenshot_annotated","description":"SoM-lite perception: screenshot JPEG with the describe_screen element ids drawn as numbered boxes at their bounds (scale fixed 1.0; path = file bypass preferred, else base64). Response also carries the same-dump `elements` array — each element has `id` (the image label, SoM space) and `i` (the tap_index/set_text_index space): to act on a labelled box read its `i` from `elements`, never feed `id` straight to tap_index (they diverge whenever a non-interactive node precedes an interactive one). ocr:true fuses rapidocr canvas/image text into BOTH the image (white inverted labels for ocr_only elements) and the elements array — same numbering space as describe_screen ocr","inputSchema":schema(
            &[("path",prop("string","output file")),("quality",prop("integer","1-100, default 80")),("ocr",prop("boolean","OCR fusion tier — white inverted labels for ocr_only elements, default false")),("ocr_mode",prop("string","fast (default) | quality"))],&[])},
        {"name":"verify_after","description":"closed-loop verify (no u2 equivalent): run one action op → settle_ms → assert on fresh dump. action={tool,args} (side-effect/read ops only); expect={exists:<sel>} and/or {absent:<sel>} and/or {text:<s>} and/or {layout_changed:<bool>} and/or {state:{match:{text|desc|class|i},checked|selected|enabled|focused:bool}} — the state kind asserts widget flags after the action (tap ok≠effect); match.i uses the same interactive index space as list_elements (ANDs with other match keys, never short-circuits); returns {action,checks,pass} — a FAILING text/exists/absent check also carries expected/actual_texts/near_miss (substring-sibling flag), a state check with found=false carries near_candidates (partial-match element summaries); passing checks carry none of these","inputSchema":schema(
            &[("action",prop("object","{tool,args} — e.g. {tool:'tap',args:{x,y}}")),("settle_ms",prop("integer","default 500")),("expect",prop("object","{exists|absent|text|layout_changed|state}"))],
            &["action","expect"])},
        {"name":"batch","description":"BATCH op array — {ops:[{inject|wait_until|query|dump|screenshot|text}]}","inputSchema":schema(
            &[("ops",prop("array","ordered ops"))],&["ops"])},
    ])
}

// ---- base64 (tiny, no dep — serve needs it for path-less binaries) -----------

fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = c.iter().fold(0u32, |a, &b| (a << 8) | b as u32) << ((3 - c.len()) * 8);
        s.push(T[(n >> 18 & 63) as usize] as char);
        s.push(T[(n >> 12 & 63) as usize] as char);
        s.push(if c.len() > 1 {
            T[(n >> 6 & 63) as usize] as char
        } else {
            '='
        });
        s.push(if c.len() > 2 {
            T[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    s
}

// ---- tests: std fake agent + stub adb, no tokio, no device -----------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::io::BufReader;
    use std::net::{SocketAddr, TcpListener};
    use std::path::Path;
    use std::rc::Rc;
    use std::sync::Mutex;
    use std::thread;
    use std::time::Duration;

    use pilotdroid_adb::{AdbTransport, DeviceInfo, Result as AdbResult, ShellOutput};
    use pilotdroid_agent::Device;
    use pilotdroid_proto::*;

    #[derive(Default)]
    struct TestAdb {
        forwards: Rc<RefCell<Vec<(String, String, String)>>>,
        /// In-memory virtual device fs backing the push/pull fakes —
        /// Rc-shared so the session transport and the agent-free sync
        /// transport factory observe the same "device".
        files: Rc<RefCell<std::collections::HashMap<String, Vec<u8>>>>,
    }

    impl AdbTransport for TestAdb {
        fn list_devices(&mut self) -> AdbResult<Vec<DeviceInfo>> {
            Ok(vec![])
        }
        fn shell(&mut self, _s: &str, _c: &str) -> AdbResult<ShellOutput> {
            Ok(ShellOutput {
                stdout: vec![],
                stderr: vec![],
                exit_code: Some(0),
            })
        }
        fn push(&mut self, _s: &str, l: &Path, r: &str) -> AdbResult<()> {
            // Host-side read errors propagate honestly (missing/unreadable
            // local) — same failure shape as the real AdbClient.
            let data = std::fs::read(l)?;
            self.files.borrow_mut().insert(r.to_string(), data);
            Ok(())
        }
        fn pull(&mut self, _s: &str, r: &str, l: &Path) -> AdbResult<()> {
            let files = self.files.borrow();
            let Some(data) = files.get(r) else {
                // adb sync FAIL frame shape — verbatim honesty is the
                // serve contract, so the fake must be able to fail.
                return Err(pilotdroid_adb::AdbError::Backend(format!(
                    "sync: remote object does not exist: {r}"
                )));
            };
            std::fs::write(l, data)?;
            Ok(())
        }
        fn forward(&mut self, s: &str, l: &str, r: &str) -> AdbResult<()> {
            self.forwards
                .borrow_mut()
                .push((s.into(), l.into(), r.into()));
            Ok(())
        }
        fn forward_remove(&mut self, _s: &str, _l: &str) -> AdbResult<()> {
            Ok(())
        }
    }

    /// Minimal control-socket fake: HELLO + INJECT + QUERY + DUMP +
    /// SCREENSHOT (tiny grey JPEG — enough for the som annotate path).
    const FAKE_DUMP: &str = concat!(
        r#"<?xml version='1.0' encoding='UTF-8' standalone='yes' ?>"#,
        r#"<hierarchy><node index="0" text="设置" resource-id="com.x:id/t" "#,
        r#"class="android.widget.TextView" package="com.x" content-desc="" "#,
        r#"clickable="true" checked="true" focused="true" "#,
        r#"bounds="[10,20][110,60]"/>"#,
        r#"<node index="1" text="" resource-id="com.x:id/e" "#,
        r#"class="android.widget.EditText" package="com.x" content-desc="输入框" "#,
        r#"clickable="true" bounds="[10,80][300,140]"/>"#,
        r#"<node index="2" text="标题" resource-id="" "#,
        r#"class="android.widget.TextView" package="com.x" content-desc="" "#,
        r#"clickable="false" enabled="false" "#,
        r#"bounds="[10,150][200,190]"/></hierarchy>"#,
    );

    /// Dump where the first node is NON-interactive — the interactive
    /// index space diverges from the full-tree space:
    ///   full:       0=装饰(non-click) 1=CheckBox 2=Label
    ///   interactive:                0=CheckBox    1=Label
    const FAKE_DUMP_DIVERGENT: &str = concat!(
        r#"<?xml version='1.0' encoding='UTF-8' standalone='yes' ?>"#,
        r#"<hierarchy><node index="0" text="装饰" resource-id="" "#,
        r#"class="android.widget.TextView" package="com.x" content-desc="" "#,
        r#"clickable="false" bounds="[10,10][200,40]"/>"#,
        r#"<node index="1" text="Checkbox 1" resource-id="com.x:id/cb" "#,
        r#"class="android.widget.CheckBox" package="com.x" content-desc="" "#,
        r#"clickable="true" checked="false" bounds="[10,50][300,100]"/>"#,
        r#"<node index="2" text="Label" resource-id="com.x:id/l" "#,
        r#"class="android.widget.TextView" package="com.x" content-desc="" "#,
        r#"clickable="true" enabled="false" bounds="[10,110][300,150]"/></hierarchy>"#,
    );

    fn spawn_fake() -> SocketAddr {
        spawn_fake_dump(FAKE_DUMP)
    }

    /// Same fake protocol surface, caller-supplied DUMP xml — for tests
    /// that need a different a11y tree shape.
    fn spawn_fake_dump(xml: &'static str) -> SocketAddr {
        spawn_fake_query(xml, false)
    }

    /// QUERY honesty knob: the default fake answers found=true always
    /// (enough for happy-path verifies); honest=true answers by exact
    /// `text="…"` attribute presence in the served xml — W5 ① failure
    /// tests need text checks that can actually FAIL. Selectors without
    /// a text key answer false (the fake only models text semantics).
    fn spawn_fake_query(xml: &'static str, honest_query: bool) -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 80)
            .encode_image(&image::RgbImage::from_pixel(360, 200, image::Rgb([180; 3])))
            .unwrap();
        thread::spawn(move || {
            while let Ok((mut sock, _)) = listener.accept() {
                while let Ok(req) = Frame::read_from(&mut sock) {
                    let (ty, payload) = match OpCode::try_from(req.header.msg_type) {
                        Ok(OpCode::Hello) => (
                            OpCode::HelloAck as u16,
                            encode(&HelloAck {
                                agent: "fake/0".into(),
                                caps: caps::INJECT | caps::QUERY,
                                ver: Some("9.9.9-fake".into()),
                                proto: None,
                                sdk: None,
                                abi: None,
                                display: None,
                                inject: None,
                            })
                            .unwrap(),
                        ),
                        Ok(OpCode::Inject) => (
                            OpCode::InjectResult as u16,
                            encode(&InjectAck {
                                ok: true,
                                events: 2,
                                ms: 1.0,
                                cost_ns: None,
                                backend: None,
                            })
                            .unwrap(),
                        ),
                        Ok(OpCode::Dump) => (
                            OpCode::Dump as u16,
                            encode(&DumpAck { xml: xml.into() }).unwrap(),
                        ),
                        Ok(OpCode::Query) => {
                            let found = if honest_query {
                                decode::<QueryReq>(&req.payload)
                                    .ok()
                                    .and_then(|q| q.selector.text)
                                    .is_some_and(|t| xml.contains(&format!("text=\"{t}\"")))
                            } else {
                                true
                            };
                            (
                                OpCode::Query as u16,
                                encode(&QueryAck {
                                    found,
                                    node: Some(NodeInfo {
                                        text: "t".into(),
                                        id: "p:id/n".into(),
                                        desc: String::new(),
                                        bounds: [0, 0, 10, 10],
                                        class: "android.widget.Button".into(),
                                        clickable: true,
                                        enabled: true,
                                        scrollable: None,
                                    }),
                                })
                                .unwrap(),
                            )
                        }
                        Ok(OpCode::Screenshot) => (
                            OpCode::Screenshot as u16,
                            encode(&ShotAck {
                                format: "jpeg".into(),
                                data: serde_bytes::ByteBuf::from(jpeg.clone()),
                                w: Some(360),
                                h: Some(200),
                                scale: Some(1.0),
                                take_ns: None,
                                enc_ns: None,
                            })
                            .unwrap(),
                        ),
                        _ => {
                            let p = encode(&ErrorAck {
                                code: "UNSUPPORTED".into(),
                                message: "fake".into(),
                            })
                            .unwrap();
                            let resp = Frame::new(
                                req.header.channel,
                                req.header.msg_type,
                                flags::RESPONSE | flags::ERROR,
                                req.header.req_id,
                                p,
                            );
                            if resp.write_to(&mut sock).is_err() {
                                break;
                            }
                            continue;
                        }
                    };
                    let resp = Frame::new(
                        req.header.channel,
                        ty,
                        flags::RESPONSE,
                        req.header.req_id,
                        payload,
                    );
                    if resp.write_to(&mut sock).is_err() {
                        break;
                    }
                }
            }
        });
        addr
    }

    /// Fake whose DUMP answer flips on the second call — drives the
    /// snapshot-stale guard (layout signature differs at tap_index time).
    fn spawn_fake_flipping() -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let dumps = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        thread::spawn(move || {
            while let Ok((mut sock, _)) = listener.accept() {
                while let Ok(req) = Frame::read_from(&mut sock) {
                    let (ty, payload) = match OpCode::try_from(req.header.msg_type) {
                        Ok(OpCode::Hello) => (
                            OpCode::HelloAck as u16,
                            encode(&HelloAck {
                                agent: "fake/0".into(),
                                caps: caps::INJECT | caps::QUERY,
                                ver: Some("9.9.9-fake".into()),
                                proto: None,
                                sdk: None,
                                abi: None,
                                display: None,
                                inject: None,
                            })
                            .unwrap(),
                        ),
                        Ok(OpCode::Dump) => {
                            let n = dumps.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                            let xml = if n == 0 {
                                concat!(
                                    r#"<?xml version='1.0'?><hierarchy>"#,
                                    r#"<node text="A" class="android.widget.TextView" "#,
                                    r#"package="com.x" clickable="true" bounds="[0,0][10,10]"/>"#,
                                    r#"</hierarchy>"#,
                                )
                            } else {
                                // bounds drifted → signature mismatch
                                concat!(
                                    r#"<?xml version='1.0'?><hierarchy>"#,
                                    r#"<node text="A" class="android.widget.TextView" "#,
                                    r#"package="com.x" clickable="true" bounds="[0,0][20,20]"/>"#,
                                    r#"</hierarchy>"#,
                                )
                            };
                            (
                                OpCode::Dump as u16,
                                encode(&DumpAck { xml: xml.into() }).unwrap(),
                            )
                        }
                        _ => {
                            let p = encode(&ErrorAck {
                                code: "UNSUPPORTED".into(),
                                message: "fake".into(),
                            })
                            .unwrap();
                            let resp = Frame::new(
                                req.header.channel,
                                req.header.msg_type,
                                flags::RESPONSE | flags::ERROR,
                                req.header.req_id,
                                p,
                            );
                            if resp.write_to(&mut sock).is_err() {
                                break;
                            }
                            continue;
                        }
                    };
                    let resp = Frame::new(
                        req.header.channel,
                        ty,
                        flags::RESPONSE,
                        req.header.req_id,
                        payload,
                    );
                    if resp.write_to(&mut sock).is_err() {
                        break;
                    }
                }
            }
        });
        addr
    }

    /// Same-GEOMETRY different-TEXT flipper: dump 0 has row "App",
    /// dump 1 has row "Activity" at the SAME bounds/class — the layout
    /// signature (pkg,class,bounds only) COLLIDES, so only the
    /// element-identity check can catch it. Models nav between two
    /// same-shape list screens (ApiDemos main → App sublist).
    fn spawn_fake_same_geometry() -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let dumps = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        thread::spawn(move || {
            while let Ok((mut sock, _)) = listener.accept() {
                while let Ok(req) = Frame::read_from(&mut sock) {
                    let (ty, payload) = match OpCode::try_from(req.header.msg_type) {
                        Ok(OpCode::Hello) => (
                            OpCode::HelloAck as u16,
                            encode(&HelloAck {
                                agent: "fake/0".into(),
                                caps: caps::INJECT | caps::QUERY,
                                ver: Some("9.9.9-fake".into()),
                                proto: None,
                                sdk: None,
                                abi: None,
                                display: None,
                                inject: None,
                            })
                            .unwrap(),
                        ),
                        Ok(OpCode::Dump) => {
                            let n = dumps.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                            let text = if n == 0 { "App" } else { "Activity" };
                            let xml = format!(
                                concat!(
                                    r#"<?xml version='1.0'?><hierarchy>"#,
                                    r#"<node text="{}" class="android.widget.TextView" "#,
                                    r#"package="com.x" clickable="true" bounds="[0,0][10,10]"/>"#,
                                    r#"</hierarchy>"#,
                                ),
                                text
                            );
                            (OpCode::Dump as u16, encode(&DumpAck { xml }).unwrap())
                        }
                        _ => {
                            let p = encode(&ErrorAck {
                                code: "UNSUPPORTED".into(),
                                message: "fake".into(),
                            })
                            .unwrap();
                            let resp = Frame::new(
                                req.header.channel,
                                req.header.msg_type,
                                flags::RESPONSE | flags::ERROR,
                                req.header.req_id,
                                p,
                            );
                            if resp.write_to(&mut sock).is_err() {
                                break;
                            }
                            continue;
                        }
                    };
                    let resp = Frame::new(
                        req.header.channel,
                        ty,
                        flags::RESPONSE,
                        req.header.req_id,
                        payload,
                    );
                    if resp.write_to(&mut sock).is_err() {
                        break;
                    }
                }
            }
        });
        addr
    }

    /// Fake that kills its FIRST accepted conn right after the HELLO
    /// handshake (simulating a newer conn taking over, ADR-007); later
    /// conns get the normal fake — drives the dead-conn self-heal.
    fn spawn_fake_kill_first() -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let first = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        thread::spawn(move || {
            while let Ok((mut sock, _)) = listener.accept() {
                let kill_after_hello = first.swap(false, std::sync::atomic::Ordering::SeqCst);
                let mut served_hello = false;
                while let Ok(req) = Frame::read_from(&mut sock) {
                    if kill_after_hello && served_hello {
                        break; // drop conn 1 — next op on it hits EOF
                    }
                    let (ty, payload) = match OpCode::try_from(req.header.msg_type) {
                        Ok(OpCode::Hello) => (
                            OpCode::HelloAck as u16,
                            encode(&HelloAck {
                                agent: "fake/0".into(),
                                caps: caps::INJECT | caps::QUERY,
                                ver: Some("9.9.9-fake".into()),
                                proto: None,
                                sdk: None,
                                abi: None,
                                display: None,
                                inject: None,
                            })
                            .unwrap(),
                        ),
                        Ok(OpCode::Inject) => (
                            OpCode::InjectResult as u16,
                            encode(&InjectAck {
                                ok: true,
                                events: 2,
                                ms: 1.0,
                                cost_ns: None,
                                backend: None,
                            })
                            .unwrap(),
                        ),
                        _ => {
                            let p = encode(&ErrorAck {
                                code: "UNSUPPORTED".into(),
                                message: "fake".into(),
                            })
                            .unwrap();
                            let resp = Frame::new(
                                req.header.channel,
                                req.header.msg_type,
                                flags::RESPONSE | flags::ERROR,
                                req.header.req_id,
                                p,
                            );
                            if resp.write_to(&mut sock).is_err() {
                                break;
                            }
                            continue;
                        }
                    };
                    let resp = Frame::new(
                        req.header.channel,
                        ty,
                        flags::RESPONSE,
                        req.header.req_id,
                        payload,
                    );
                    if resp.write_to(&mut sock).is_err() {
                        break;
                    }
                    if ty == OpCode::HelloAck as u16 {
                        served_hello = true;
                    }
                }
            }
        });
        addr
    }

    fn serve_once(lines: &str) -> Vec<Value> {
        serve_once_at(lines, spawn_fake())
    }

    type VirtualFs = Rc<RefCell<std::collections::HashMap<String, Vec<u8>>>>;

    fn serve_once_at(lines: &str, addr: SocketAddr) -> Vec<Value> {
        serve_once_fs(lines, addr).0
    }

    /// serve_once_at + the shared virtual device fs — push/pull tests
    /// assert on what landed "on device" through the sync transport.
    fn serve_once_fs(lines: &str, addr: SocketAddr) -> (Vec<Value>, VirtualFs) {
        let files: VirtualFs = Rc::new(RefCell::new(std::collections::HashMap::new()));
        let mut adb = Some(TestAdb {
            files: files.clone(),
            ..Default::default()
        });
        let mut out = Vec::new();
        let files2 = files.clone();
        run(
            std::io::Cursor::new(lines.as_bytes().to_vec()),
            &mut out,
            Some("fake0".to_string()),
            move |_se: &str| {
                Device::with_transport(adb.take().unwrap(), "fake0")
                    .session_opts(Some(addr.port()), "pilotdroid_agent")
                    .map_err(Into::into)
            },
            || Ok(vec![("fake0".to_string(), "device".to_string())]),
            move || {
                Ok(TestAdb {
                    files: files2.clone(),
                    ..Default::default()
                })
            },
        )
        .unwrap();
        let resps = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        (resps, files)
    }

    /// Bind an adjacent (control, control+1) port pair — the media
    /// socket must sit at control_port+1 for attach_media's heuristic.
    /// Probing avoids :0 races between parallel tests.
    fn watch_pair() -> (TcpListener, TcpListener, SocketAddr) {
        for _ in 0..60 {
            let probe = TcpListener::bind("127.0.0.1:0").unwrap();
            let p = probe.local_addr().unwrap().port();
            drop(probe);
            let Ok(ctrl) = TcpListener::bind(("127.0.0.1", p - 1)) else {
                continue;
            };
            let Ok(media) = TcpListener::bind(("127.0.0.1", p)) else {
                continue;
            };
            let addr = ctrl.local_addr().unwrap();
            return (ctrl, media, addr);
        }
        panic!("no free adjacent port pair for watch fake");
    }

    /// Media socket: push each (delay_ms, req_id, payload) as a ch=1
    /// msg_type 0x0002 ui_event, then hold the conn open.
    fn spawn_media(l: TcpListener, frames: Vec<(u64, u32, Vec<u8>)>) {
        thread::spawn(move || {
            if let Ok((mut msock, _)) = l.accept() {
                for (delay, rid, payload) in frames {
                    thread::sleep(Duration::from_millis(delay));
                    let f = Frame::new(
                        Channel::Media,
                        pilotdroid_proto::payload::MSG_WATCH_HIT,
                        flags::STREAM_MORE,
                        rid,
                        payload,
                    );
                    if f.write_to(&mut msock).is_err() {
                        break;
                    }
                }
                thread::sleep(Duration::from_secs(5));
            }
        });
    }

    /// Control side shared by watch fakes: WatchArm → {armed,
    /// watch_id:seq}, WatchDisarm counted.
    fn watch_ctrl(listener: TcpListener, disarms: std::sync::Arc<std::sync::atomic::AtomicUsize>) {
        use std::sync::atomic::{AtomicU32, Ordering};
        let arm_seq = std::sync::Arc::new(AtomicU32::new(0));
        thread::spawn(move || {
            while let Ok((mut sock, _)) = listener.accept() {
                let disarms = disarms.clone();
                let arm_seq = arm_seq.clone();
                thread::spawn(move || {
                    while let Ok(req) = Frame::read_from(&mut sock) {
                        let (ty, payload) = match OpCode::try_from(req.header.msg_type) {
                            Ok(OpCode::Hello) => (
                                OpCode::HelloAck as u16,
                                encode(&HelloAck {
                                    agent: "fake/0".into(),
                                    caps: caps::INJECT | caps::QUERY,
                                    ver: Some("9.9.9-fake".into()),
                                    proto: None,
                                    sdk: None,
                                    abi: None,
                                    display: None,
                                    inject: None,
                                })
                                .unwrap(),
                            ),
                            Ok(OpCode::WatchArm) => (
                                OpCode::WatchArm as u16,
                                encode(&WatchArmAck {
                                    armed: true,
                                    watch_id: arm_seq.fetch_add(1, Ordering::SeqCst) + 1,
                                })
                                .unwrap(),
                            ),
                            Ok(OpCode::WatchDisarm) => {
                                disarms.fetch_add(1, Ordering::SeqCst);
                                (
                                    OpCode::WatchDisarm as u16,
                                    encode(&WatchDisarmAck { disarmed: true }).unwrap(),
                                )
                            }
                            Ok(OpCode::StreamCtrl) => {
                                let r: StreamCtrlReq = decode(&req.payload).unwrap();
                                let p = match r.op {
                                    StreamOp::Start => encode(&StreamStartAck {
                                        ok: true,
                                        socket: "pilotdroid_agent_media".into(),
                                        effective_fps_hint: None,
                                    })
                                    .unwrap(),
                                    StreamOp::Stop => encode(&StreamStopAck {
                                        ok: true,
                                        frames_sent: 3,
                                        dropped: 0,
                                    })
                                    .unwrap(),
                                };
                                (OpCode::StreamCtrl as u16, p)
                            }
                            _ => {
                                let p = encode(&ErrorAck {
                                    code: "UNSUPPORTED".into(),
                                    message: "fake".into(),
                                })
                                .unwrap();
                                let resp = Frame::new(
                                    req.header.channel,
                                    req.header.msg_type,
                                    flags::RESPONSE | flags::ERROR,
                                    req.header.req_id,
                                    p,
                                );
                                if resp.write_to(&mut sock).is_err() {
                                    break;
                                }
                                continue;
                            }
                        };
                        let resp = Frame::new(
                            req.header.channel,
                            ty,
                            flags::RESPONSE,
                            req.header.req_id,
                            payload,
                        );
                        if resp.write_to(&mut sock).is_err() {
                            break;
                        }
                    }
                });
            }
        });
    }

    /// Watch-capable fake: WatchArm → {armed, watch_id:seq},
    /// WatchDisarm counted; a media listener at addr+1 pushes the given
    /// WATCH_HIT frames at the given delays, then stays open.
    fn spawn_fake_watch(
        hits: Vec<(u64, u32)>,
    ) -> (SocketAddr, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
        let (ctrl, media, addr) = watch_pair();
        let disarms = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        watch_ctrl(ctrl, disarms.clone());
        let frames = hits
            .into_iter()
            .map(|(delay, wid)| {
                (
                    delay,
                    wid,
                    encode(&WatchHit {
                        watch_id: wid,
                        matched: true,
                        waited_ms: delay,
                        action_ok: Some(true),
                        node: None,
                    })
                    .unwrap(),
                )
            })
            .collect();
        spawn_media(media, frames);
        (addr, disarms)
    }

    /// Watch fake whose media channel pushes a `watch_dead` ui_event
    /// (agent ≥0.7.4 abnormal watcher death) — same 0x0002 slot,
    /// discriminated by `type:"watch_dead"`. The control side re-arms
    /// (watch_ctrl hands out the next watch_id).
    fn spawn_fake_watch_dead() -> SocketAddr {
        let (ctrl, media, addr) = watch_pair();
        watch_ctrl(
            ctrl,
            std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        );
        spawn_media(
            media,
            vec![(
                120,
                0,
                encode(&WatchDeadEvent {
                    r#type: "watch_dead".into(),
                    watch_id: 1,
                    waited_ms: 500,
                    error: "poll fault".into(),
                })
                .unwrap(),
            )],
        );
        addr
    }

    /// Watch fake whose media channel pushes a toast ui_event (agent
    /// ≥0.7.1 a11y listener) instead of a WATCH_HIT — same ch=1
    /// msg_type 0x0002 slot, discriminated by `type:"toast"`.
    fn spawn_fake_toast() -> SocketAddr {
        let (ctrl, media, addr) = watch_pair();
        let disarms = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        watch_ctrl(ctrl, disarms);
        spawn_media(
            media,
            vec![(
                80,
                0,
                encode(&pilotdroid_proto::payload::ToastEvent {
                    r#type: "toast".into(),
                    pkg: "com.x".into(),
                    has_parcel: false,
                    text: vec!["hi toast".into()],
                })
                .unwrap(),
            )],
        );
        addr
    }

    /// Revivable fake: conn 1 serves `kill_after` non-HELLO requests
    /// then dies (agent crash); later conns serve normally. Watch ids
    /// restart at 1 per conn (a restarted agent re-allocates) and
    /// WatchDisarm calls are counted per conn — the test asserts the
    /// post-recovery conn only sees disarms for its own watchers.
    /// Returns (control addr, per-conn disarm counts).
    fn spawn_fake_revive(kill_after: usize) -> (SocketAddr, std::sync::Arc<Mutex<Vec<usize>>>) {
        use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
        let (ctrl, media, addr) = watch_pair();
        let disarms: std::sync::Arc<Mutex<Vec<usize>>> =
            std::sync::Arc::new(Mutex::new(Vec::new()));
        let conn_seq = std::sync::Arc::new(AtomicUsize::new(0));
        {
            let disarms = disarms.clone();
            thread::spawn(move || {
                while let Ok((mut sock, _)) = ctrl.accept() {
                    let idx = conn_seq.fetch_add(1, Ordering::SeqCst);
                    disarms.lock().unwrap().push(0);
                    let disarms = disarms.clone();
                    thread::spawn(move || {
                        let arm_seq = AtomicU32::new(0);
                        let mut served = 0usize;
                        while let Ok(req) = Frame::read_from(&mut sock) {
                            let (ty, payload) = match OpCode::try_from(req.header.msg_type) {
                                Ok(OpCode::Hello) => (
                                    OpCode::HelloAck as u16,
                                    encode(&HelloAck {
                                        agent: "fake/0".into(),
                                        caps: caps::INJECT | caps::QUERY,
                                        ver: Some("9.9.9-fake".into()),
                                        proto: None,
                                        sdk: None,
                                        abi: None,
                                        display: None,
                                        inject: None,
                                    })
                                    .unwrap(),
                                ),
                                Ok(OpCode::WatchArm) => (
                                    OpCode::WatchArm as u16,
                                    encode(&WatchArmAck {
                                        armed: true,
                                        watch_id: arm_seq.fetch_add(1, Ordering::SeqCst) + 1,
                                    })
                                    .unwrap(),
                                ),
                                Ok(OpCode::WatchDisarm) => {
                                    disarms.lock().unwrap()[idx] += 1;
                                    (
                                        OpCode::WatchDisarm as u16,
                                        encode(&WatchDisarmAck { disarmed: true }).unwrap(),
                                    )
                                }
                                Ok(OpCode::Dump) => (
                                    OpCode::Dump as u16,
                                    encode(&DumpAck {
                                        xml: "<hierarchy/>".into(),
                                    })
                                    .unwrap(),
                                ),
                                _ => continue,
                            };
                            let resp = Frame::new(
                                req.header.channel,
                                ty,
                                flags::RESPONSE,
                                req.header.req_id,
                                payload,
                            );
                            if resp.write_to(&mut sock).is_err() {
                                break;
                            }
                            if ty != OpCode::HelloAck as u16 {
                                served += 1;
                                if idx == 0 && served >= kill_after {
                                    // Agent "crashes": conn dies mid-
                                    // session — next client op sees EOF.
                                    let _ = sock.shutdown(std::net::Shutdown::Both);
                                    break;
                                }
                            }
                        }
                    });
                }
            });
        }
        // Media conn: accept and hold each conn (watch_attach needs
        // it; a dropped conn reads as EOF and stops the demux early).
        // No events are pushed for this test.
        thread::spawn(move || {
            let mut held = Vec::new();
            while let Ok((s, _)) = media.accept() {
                held.push(s);
            }
        });
        (addr, disarms)
    }

    #[test]
    fn watch_push_hit_arrives_as_notification() {
        // arm(push:true) → hit pushed as a JSON-RPC notification between
        // responses (demux); every stdout line stays a complete frame —
        // single-writer loop means no interleave tearing by construction.
        let (addr, _disarms) = spawn_fake_watch(vec![(80, 1)]);
        let resps = serve_once_at(
            &json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                    "params":{"name":"watch_arm","arguments":{"text":"OK","push":true}}})
            .to_string(),
            addr,
        );
        assert_eq!(resps[0]["result"]["isError"], false);
        let body: Value =
            serde_json::from_str(resps[0]["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        assert_eq!(body["armed"], true);
        let notes: Vec<&Value> = resps
            .iter()
            .filter(|v| v["method"].as_str() == Some("notifications/pilotdroid/watch_hit"))
            .collect();
        assert_eq!(
            notes.len(),
            1,
            "expected one watch_hit notification: {resps:?}"
        );
        assert_eq!(notes[0]["params"]["watch_id"], 1);
        assert_eq!(notes[0]["params"]["matched"], true);
    }

    #[test]
    fn watch_push_eof_disarms_armed() {
        // Client stdin EOF while a push watcher is armed → serve
        // auto-disarms it before exit (armed rules must not outlive the
        // MCP session — Track A demux contract).
        let (addr, disarms) = spawn_fake_watch(vec![]);
        let _ = serve_once_at(
            &json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                    "params":{"name":"watch_arm","arguments":{"text":"OK","push":true}}})
            .to_string(),
            addr,
        );
        // The EOF-disarm may still be in flight right at return — wait.
        for _ in 0..40 {
            if disarms.load(std::sync::atomic::Ordering::SeqCst) >= 1 {
                return;
            }
            thread::sleep(Duration::from_millis(25));
        }
        panic!("no disarm issued on client EOF");
    }

    #[test]
    fn watch_push_mixed_hit_buffers_to_watch_events() {
        // push watcher + pull watcher armed together: the non-push hit
        // consumed by the demux buffers for watch_events (degrade path);
        // the push hit surfaces as a notification.
        let (addr, _disarms) = spawn_fake_watch(vec![(60, 2), (120, 1)]);
        let resps = serve_once_at(
            &[
                json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                       "params":{"name":"watch_arm","arguments":{"text":"OK","push":true}}})
                .to_string(),
                json!({"jsonrpc":"2.0","id":2,"method":"tools/call",
                       "params":{"name":"watch_arm","arguments":{"text":"NO","push":false}}})
                .to_string(),
                json!({"jsonrpc":"2.0","id":3,"method":"tools/call",
                       "params":{"name":"watch_events","arguments":{}}})
                .to_string(),
            ]
            .join("\n"),
            addr,
        );
        let notes: Vec<&Value> = resps
            .iter()
            .filter(|v| v["method"].as_str() == Some("notifications/pilotdroid/watch_hit"))
            .collect();
        assert_eq!(notes.len(), 1, "only the push hit notifies: {resps:?}");
        assert_eq!(notes[0]["params"]["watch_id"], 1);
        let ev: Value =
            serde_json::from_str(resps[3]["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        assert_eq!(ev["type"], "watch_hit");
        assert_eq!(ev["hit"]["watch_id"], 2, "non-push hit must be pullable");
    }

    #[test]
    fn verify_after_runs_action_then_asserts() {
        // tap + exists(text) → pass; absent(...) → not found → also pass.
        let resps = serve_once(
            &[
                json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                       "params":{"name":"verify_after","arguments":{
                           "action":{"tool":"tap","args":{"x":1,"y":2}},
                           "settle_ms":10,
                           "expect":{"exists":{"text":"OK"}}}}})
                .to_string(),
                json!({"jsonrpc":"2.0","id":2,"method":"tools/call",
                       "params":{"name":"verify_after","arguments":{
                           "action":{"tool":"tap","args":{"x":1,"y":2}},
                           "settle_ms":10,
                           "expect":{"absent":{"text":"NEVER_THERE"}}}}})
                .to_string(),
            ]
            .join("\n"),
        );
        // Fake Query always found=true → exists passes, absent fails.
        for (i, want_pass) in [(0usize, true), (1usize, false)] {
            let body: Value =
                serde_json::from_str(resps[i]["result"]["content"][0]["text"].as_str().unwrap())
                    .unwrap();
            assert_eq!(body["pass"], want_pass, "case {i}: {body}");
            assert_eq!(body["action"]["ok"], true);
        }
        let body: Value =
            serde_json::from_str(resps[0]["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        assert_eq!(body["checks"][0]["kind"], "exists");
    }

    #[test]
    fn verify_after_state_predicate() {
        // The fake dump: node0 设置 checked+focused, node2 标题
        // enabled=false. State checks must read post-action widget
        // flags — both true and false assertions, plus a mismatch.
        let resps = serve_once(
            &[
                json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                       "params":{"name":"verify_after","arguments":{
                           "action":{"tool":"tap","args":{"x":1,"y":2}},
                           "settle_ms":10,
                           "expect":{"state":{"match":{"text":"设置"},
                                              "checked":true}}}}})
                .to_string(),
                json!({"jsonrpc":"2.0","id":2,"method":"tools/call",
                       "params":{"name":"verify_after","arguments":{
                           "action":{"tool":"tap","args":{"x":1,"y":2}},
                           "settle_ms":10,
                           "expect":{"state":{"match":{"text":"标题"},
                                              "enabled":false}}}}})
                .to_string(),
                json!({"jsonrpc":"2.0","id":3,"method":"tools/call",
                       "params":{"name":"verify_after","arguments":{
                           "action":{"tool":"tap","args":{"x":1,"y":2}},
                           "settle_ms":10,
                           "expect":{"state":{"match":{"text":"设置"},
                                              "checked":false}}}}})
                .to_string(),
            ]
            .join("\n"),
        );
        let bodies: Vec<Value> = resps
            .iter()
            .map(|r| {
                serde_json::from_str(r["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
            })
            .collect();
        assert_eq!(bodies[0]["pass"], true, "checked:true hit: {bodies:?}");
        assert_eq!(bodies[0]["checks"][0]["kind"], "state");
        assert_eq!(bodies[1]["pass"], true, "enabled:false hit: {bodies:?}");
        assert_eq!(bodies[2]["pass"], false, "mismatch must fail");
        assert_eq!(bodies[2]["checks"][0]["mismatched"]["checked"]["got"], true);
    }

    #[test]
    fn verify_after_state_match_i_interactive_space() {
        // FAKE_DUMP_DIVERGENT: full-tree [装饰0, Checkbox1, Label2] vs
        // interactive [Checkbox0, Label1]. match.i must resolve in the
        // INTERACTIVE space (same numbering as list_elements), and i
        // must AND with other match keys — never short-circuit.
        let call = |expect: Value| {
            json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                   "params":{"name":"verify_after","arguments":{
                       "action":{"tool":"tap","args":{"x":1,"y":2}},
                       "settle_ms":10,
                       "expect": expect}}})
            .to_string()
        };
        let resps = serve_once_at(
            &[
                // i=2 exists only in the full tree — interactive space
                // has no such index → not found.
                call(json!({"state":{"match":{"i":2}, "checked":false}})),
                // i=1 interactive = Label; text "Checkbox 1" must also
                // hold — i must not short-circuit the other keys.
                call(json!({"state":{"match":{"i":1,"text":"Checkbox 1"},
                                    "checked":false}})),
                // Positive AND: i=1 + text Label + enabled:false all hold.
                call(json!({"state":{"match":{"i":1,"text":"Label"},
                                    "enabled":false}})),
                // Positive i-only in interactive space: i=0 = CheckBox.
                call(json!({"state":{"match":{"i":0}, "checked":false}})),
            ]
            .join("\n"),
            spawn_fake_dump(FAKE_DUMP_DIVERGENT),
        );
        let bodies: Vec<Value> = resps
            .iter()
            .map(|r| {
                serde_json::from_str(r["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
            })
            .collect();
        assert_eq!(
            bodies[0]["checks"][0]["found"], false,
            "i=2 must not resolve in interactive space: {bodies:?}"
        );
        assert_eq!(
            bodies[1]["checks"][0]["found"], false,
            "i+text must AND, not short-circuit: {bodies:?}"
        );
        assert_eq!(bodies[2]["checks"][0]["found"], true, "{bodies:?}");
        assert_eq!(
            bodies[2]["pass"], true,
            "enabled:false on interactive i=1: {bodies:?}"
        );
        assert_eq!(bodies[3]["checks"][0]["found"], true, "{bodies:?}");
        assert_eq!(
            bodies[3]["pass"], true,
            "checked:false on interactive i=0: {bodies:?}"
        );
    }

    #[test]
    fn watch_dead_event_notifies_and_rearms() {
        // armed push watcher dies abnormally agent-side → watch_dead
        // ui_event → notification (never silent) + bounded auto re-arm.
        let resps = serve_once_at(
            &json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                    "params":{"name":"watch_arm",
                              "arguments":{"text":"OK","push":true}}})
            .to_string(),
            spawn_fake_watch_dead(),
        );
        let notes: Vec<_> = resps
            .iter()
            .filter(|v| v["method"].as_str() == Some("notifications/pilotdroid/watch_dead"))
            .collect();
        assert_eq!(notes.len(), 1, "watch_dead must notify: {resps:?}");
        assert_eq!(notes[0]["params"]["error"], "poll fault");
        assert_eq!(notes[0]["params"]["armed"], true);
        assert_eq!(notes[0]["params"]["rearmed"], true);
        assert_eq!(notes[0]["params"]["new_watch_id"], 2);
    }

    #[test]
    fn describe_screen_and_annotated_shot() {
        // SoM tools over the fake dump: 3 useful nodes (the fake's
        // non-clickable node carries text → still useful per the filter).
        let resps = serve_once(
            &[
                json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                       "params":{"name":"describe_screen","arguments":{}}})
                .to_string(),
                json!({"jsonrpc":"2.0","id":2,"method":"tools/call",
                       "params":{"name":"screenshot_annotated","arguments":{}}})
                .to_string(),
            ]
            .join("\n"),
        );
        let body: Value =
            serde_json::from_str(resps[0]["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        assert_eq!(body["elements"].as_array().unwrap().len(), 3);
        assert!(body["text"].as_str().unwrap().contains("#1 [60,40]"));
        let ann: Value =
            serde_json::from_str(resps[1]["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        assert_eq!(ann["format"], "jpeg");
        assert!(ann["bytes"].as_u64().unwrap() > 100);
        assert!(ann["b64"].as_str().unwrap().len() > 100);
    }

    #[test]
    fn annotated_elements_resolve_image_label_to_i() {
        // `id` is the image label (SoM space); `i` is the interactive
        // space tap_index consumes — annotated now returns the same-dump
        // elements array carrying BOTH, so a labelled box resolves to an
        // action index directly. DIVERGENT dump: the useful filter keeps
        // the non-interactive 装饰 (#1), so Checkbox is id=2 but i=0.
        let resps = serve_once_at(
            &[
                json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                       "params":{"name":"screenshot_annotated","arguments":{}}})
                .to_string(),
                json!({"jsonrpc":"2.0","id":2,"method":"tools/call",
                       "params":{"name":"tap_index","arguments":{"i":0}}})
                .to_string(),
                json!({"jsonrpc":"2.0","id":3,"method":"tools/call",
                       "params":{"name":"tap_index","arguments":{"i":2}}})
                .to_string(),
            ]
            .join("\n"),
            spawn_fake_dump(FAKE_DUMP_DIVERGENT),
        );
        let ann: Value =
            serde_json::from_str(resps[0]["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        let els = ann["elements"].as_array().unwrap();
        assert_eq!(els.len(), 3);
        assert_eq!(els[1]["id"], 2);
        assert_eq!(els[1]["i"], 0);
        // correct consumption: i=0 (from elements, not the image label)
        // taps the checkbox's own bounds — snapshot armed by annotated.
        let tap: Value =
            serde_json::from_str(resps[1]["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        assert_eq!(tap["bounds"], els[1]["bounds"]);
        // mis-consumption (image label 2 fed as i) is REJECTED loudly —
        // only 2 interactive elements exist, so `i:2` is out of range.
        let err = resps[2]["result"]["content"][0]["text"].as_str().unwrap();
        assert!(err.contains("out of range"), "unexpected err: {err}");
    }

    #[test]
    fn watch_events_quiet_media_reports_timeout_union() {
        // A media conn that accepts then stays silent → the read deadline
        // yields {type:"timeout"} as a normal result (isError stays false;
        // real errors still surface isError).
        let addr = spawn_fake();
        let media = TcpListener::bind(("127.0.0.1", addr.port() + 1)).unwrap();
        thread::spawn(move || {
            let _sock = media.accept().unwrap().0; // stay open, say nothing
            thread::sleep(Duration::from_secs(10));
        });
        let resps = serve_once_at(
            &json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                    "params":{"name":"watch_events","arguments":{}}})
            .to_string(),
            addr,
        );
        assert_eq!(resps[0]["result"]["isError"], false);
        let body: Value =
            serde_json::from_str(resps[0]["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        assert_eq!(body["type"], "timeout");
    }

    #[test]
    fn handshake_then_tools_call_in_serial_order() {
        // MCP handshake sequence + pipelined tools/call: the serial queue
        // guarantees ordered, non-interleaved responses.
        let resps = serve_once(
            &[
                r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}"#,
                r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
                r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
                r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"tap","arguments":{"x":1,"y":2}}}"#,
                r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"exists","arguments":{"text":"OK"}}}"#,
            ]
            .join("\n"),
        );
        assert_eq!(resps.len(), 4, "notification must not get a response");
        assert_eq!(resps[0]["id"], 0);
        assert_eq!(resps[0]["result"]["serverInfo"]["name"], "pilotdroid");
        assert_eq!(resps[0]["result"]["protocolVersion"], "2024-11-05");
        // initialize eagerly connected → HELLO.ver is transparent through.
        assert_eq!(resps[0]["result"]["serverInfo"]["agentVer"], "9.9.9-fake");
        // tools/list: full v1 catalogue incl. stream tools.
        let names: Vec<&str> = resps[1]["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        for t in [
            "tap",
            "stream_start",
            "stream_read",
            "scroll",
            "app_current",
        ] {
            assert!(names.contains(&t), "missing tool {t} in {names:?}");
        }
        // tools/call responses in request order (serial queue, no interleave).
        assert_eq!(resps[2]["id"], 2);
        assert_eq!(resps[3]["id"], 3);
        assert_eq!(resps[2]["result"]["isError"], false);
        let body: Value =
            serde_json::from_str(resps[2]["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        assert_eq!(body["ok"], true);
        let body3: Value =
            serde_json::from_str(resps[3]["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        assert_eq!(body3["exists"], true);
    }

    #[test]
    fn protocol_version_whitelist_negotiation() {
        // Supported offer → echoed; unknown offer → our newest, never
        // an echo of a version we don't implement.
        let resps = serve_once(
            &[
                r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"9999-01-01","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}"#,
                r#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}"#,
            ]
            .join("\n"),
        );
        assert_eq!(resps[0]["result"]["protocolVersion"], "2025-11-25");
        assert_eq!(resps[1]["result"]["protocolVersion"], "2025-11-25");
    }

    #[test]
    fn element_index_tools() {
        // Observation surface: list → tap_index → set_text_index all
        // resolve bounds-center from the same snapshot.
        let resps = serve_once(
            &[
                r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"list_elements","arguments":{}}}"#,
                r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"tap_index","arguments":{"i":1}}}"#,
                r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"tap_index","arguments":{"i":9}}}"#,
            ]
            .join("\n"),
        );
        let body: Value =
            serde_json::from_str(resps[0]["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        assert_eq!(body["count"], 2);
        let e0 = &body["elements"][0];
        assert_eq!(e0["i"], 0);
        assert_eq!(e0["text"], "设置");
        assert_eq!(e0["class"], "TextView"); // simple name
        assert_eq!(e0["bounds"], json!([10, 20, 110, 60]));
        assert_eq!(e0["clickable"], true);
        assert_eq!(body["elements"][1]["editable"], true); // EditText
                                                           // tap_index hits the EditText center: (10+300)/2=155, (80+140)/2=110
        let tap: Value =
            serde_json::from_str(resps[1]["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        assert_eq!(tap["i"], 1);
        assert_eq!(tap["result"]["ok"], true);
        // out-of-range index → tool error, not protocol error
        assert_eq!(resps[2]["result"]["isError"], true);
    }

    #[test]
    fn list_elements_interactive_only_filters() {
        // Default keeps only interactive nodes (the non-clickable 标题
        // TextView is filtered out); interactive_only=false lists all 3.
        let resps = serve_once(
            &[
                r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"list_elements","arguments":{"interactive_only":false}}}"#,
            ]
            .join("\n"),
        );
        let body: Value =
            serde_json::from_str(resps[0]["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        assert_eq!(body["count"], 3);
        assert_eq!(body["interactive_only"], false);
        assert_eq!(body["elements"][2]["text"], "标题");
        assert!(body["elements"][2].get("clickable").is_none()); // false elided
    }

    #[test]
    fn injection_note_partial_injection_augmented() {
        // W5-ext §98: events<expected → actionable note; pass path untouched.
        let mut bad = json!({"ok": false, "events": 1, "ms": 12.0});
        augment_injection_note(&mut bad, 2);
        let note = bad["injection_note"].as_str().expect("note attached");
        assert!(note.contains("1/2"), "count in note: {note}");
        assert!(note.contains("window transition"), "cause: {note}");
        assert!(note.contains("Retry"), "recovery recipe: {note}");
        // pass path: zero augmentation (zero token tax)
        let mut good = json!({"ok": true, "events": 2, "ms": 9.0});
        augment_injection_note(&mut good, 2);
        assert!(good.get("injection_note").is_none());
        // missing events field treated as delivered (no false positive)
        let mut bare = json!({"ok": true});
        augment_injection_note(&mut bare, 2);
        assert!(bare.get("injection_note").is_none());
    }

    #[test]
    fn tap_index_rejects_stale_snapshot() {
        // list_elements snapshots layout A; the flipping fake serves
        // layout B at guard time → "snapshot stale" tool error.
        let resps = serve_once_at(
            &[
                r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"list_elements","arguments":{}}}"#,
                r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"tap_index","arguments":{"i":0}}}"#,
            ]
            .join("\n"),
            spawn_fake_flipping(),
        );
        assert_eq!(resps[1]["result"]["isError"], true);
        let text = resps[1]["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("stale"), "expected stale error, got {text}");
        // W5 ②: the stale error now carries the drift type, the
        // triggering element's last-known state (tap_index consumed i=0
        // — text "A" at [0,0][10,10] in layout A) and the recovery
        // recipe, all on one JSON-ish line.
        assert!(text.contains("diff=layout"), "drift type missing: {text}");
        assert!(
            text.contains("target={text:\"A\""),
            "element context missing: {text}"
        );
        assert!(text.contains("bounds:[0,0,10,10]"), "got {text}");
        assert!(
            text.contains(
                "re-observe with describe_screen/list_elements, then retry with fresh index"
            ),
            "recovery recipe missing: {text}"
        );
    }

    #[test]
    fn index_tools_require_snapshot_first() {
        // tap_index before any list_elements → tool error naming the fix.
        let resps = serve_once(
            &[
                r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"tap_index","arguments":{"i":0}}}"#,
            ]
            .join("\n"),
        );
        assert_eq!(resps[0]["result"]["isError"], true);
        let text = resps[0]["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("list_elements"), "got {text}");
    }

    #[test]
    fn describe_arms_snapshot_for_tap_index() {
        // Fresh session, NO list_elements: describe_screen arms the
        // index snapshot from its own dump — `i` in its output is
        // directly consumable (describe→tap_index is one layout,
        // no TOCTOU window). DIVERGENT dump: SoM id≠interactive i.
        let resps = serve_once_at(
            &[
                r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"describe_screen","arguments":{}}}"#,
                r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"tap_index","arguments":{"i":0}}}"#,
            ]
            .join("\n"),
            spawn_fake_dump(FAKE_DUMP_DIVERGENT),
        );
        let body: Value =
            serde_json::from_str(resps[0]["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        // Checkbox is SoM id 2 but interactive i 0 — tap_index must
        // hit i=0 (Checkbox bounds), not the SoM-id-2 element.
        assert_eq!(body["elements"][1]["id"], 2);
        assert_eq!(body["elements"][1]["i"], 0);
        assert_ne!(
            resps[1]["result"]["isError"], true,
            "describe→tap_index failed: {}",
            resps[1]["result"]["content"][0]["text"]
        );
        let tap: Value =
            serde_json::from_str(resps[1]["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        assert_eq!(tap["i"], 0);
        assert_eq!(tap["bounds"], json!([10, 50, 300, 100])); // Checkbox
    }

    #[test]
    fn describe_snapshot_stale_on_drift() {
        // The armed snapshot guards describe→tap atomically: layout A
        // described, layout B at guard time → stale error naming the
        // provenance (describe_screen), not a silent wrong tap.
        let resps = serve_once_at(
            &[
                r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"describe_screen","arguments":{}}}"#,
                r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"tap_index","arguments":{"i":0}}}"#,
            ]
            .join("\n"),
            spawn_fake_flipping(),
        );
        assert_eq!(resps[1]["result"]["isError"], true);
        let text = resps[1]["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("stale"), "expected stale error, got {text}");
        assert!(
            text.contains("describe_screen"),
            "expected provenance, got {text}"
        );
    }

    #[test]
    fn describe_snapshot_stale_same_geometry() {
        // Benchmark catch (frozen-v1 stale_layout_guard): nav to a
        // screen with IDENTICAL tree geometry but different row text —
        // the layout signature collides (it ignores text on purpose),
        // so the element-identity check must reject the tap: without it
        // tap_index{i} silently taps whatever now sits in the slot.
        let resps = serve_once_at(
            &[
                r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"describe_screen","arguments":{}}}"#,
                r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"tap_index","arguments":{"i":0}}}"#,
            ]
            .join("\n"),
            spawn_fake_same_geometry(),
        );
        assert_eq!(resps[1]["result"]["isError"], true);
        let text = resps[1]["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("stale"), "expected stale error, got {text}");
        assert!(text.contains("element 0 changed"), "got {text}");
        // W5 ②: same-geometry identity drift is its own diff type.
        assert!(text.contains("diff=element"), "drift type missing: {text}");
    }

    #[test]
    fn verify_after_state_empty_match_errors() {
        // expect.state with `match:{}` (no selector keys) used to
        // silently return found:false — now an explicit tool error.
        let resps = serve_once_at(
            &[
                r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"verify_after","arguments":{"action":{"tool":"dump","args":{}},"expect":{"state":{"match":{},"checked":true}}}}}"#,
            ]
            .join("\n"),
            spawn_fake_dump(FAKE_DUMP_DIVERGENT),
        );
        assert_eq!(resps[0]["result"]["isError"], true);
        let text = resps[0]["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("no selector keys"), "got {text}");
    }

    #[test]
    fn verify_text_fail_carries_actual_vs_expected() {
        // W5 ①: honest-query fake — "设置X" is NOT on screen (the dump
        // has exactly "设置") so the text check fails and must carry
        // expected/actual_texts + near_miss ("设置" is a substring
        // sibling of "设置X" — the classic miswritten-text shape).
        // The PASSING verify right after must carry NONE of these
        // (zero token tax on the happy path).
        let call = |expect: Value, id: u32| {
            json!({"jsonrpc":"2.0","id":id,"method":"tools/call",
                   "params":{"name":"verify_after","arguments":{
                       "action":{"tool":"tap","args":{"x":1,"y":2}},
                       "settle_ms":10,
                       "expect":expect}}})
            .to_string()
        };
        let resps = serve_once_at(
            &[
                call(json!({"text":"设置X"}), 1),
                call(json!({"text":"设置"}), 2),
                call(json!({"absent":{"text":"设置"}}), 3),
            ]
            .join("\n"),
            spawn_fake_query(FAKE_DUMP, true),
        );
        let body = |i: usize| -> Value {
            serde_json::from_str(resps[i]["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap()
        };
        // failing text check: full diff context
        let b0 = body(0);
        assert_eq!(b0["pass"], false, "{b0}");
        let c = &b0["checks"][0];
        assert_eq!(c["kind"], "text");
        assert_eq!(c["expected"], "设置X", "{c}");
        let texts = c["actual_texts"].as_array().expect("actual_texts missing");
        assert!(
            texts.iter().any(|t| t == "设置"),
            "actual_texts must list on-screen text: {c}"
        );
        assert_eq!(c["near_miss"], "设置", "substring sibling must flag: {c}");
        // passing text check: zero augmentation
        let b1 = body(1);
        assert_eq!(b1["pass"], true, "{b1}");
        let c1 = &b1["checks"][0];
        assert!(c1.get("actual_texts").is_none(), "pass must not pay: {c1}");
        assert!(c1.get("expected").is_none(), "{c1}");
        assert!(c1.get("near_miss").is_none(), "{c1}");
        // absent failure (element IS present): augmented, but exact
        // equality is not a near_miss
        let b2 = body(2);
        assert_eq!(b2["pass"], false, "{b2}");
        let c2 = &b2["checks"][0];
        assert_eq!(c2["kind"], "absent");
        assert_eq!(c2["expected"], json!({"text":"设置"}), "{c2}");
        assert!(c2.get("actual_texts").is_some(), "{c2}");
        assert!(
            c2.get("near_miss").is_none(),
            "exact hit is not a miss: {c2}"
        );
    }

    #[test]
    fn verify_state_not_found_near_candidates() {
        // W5 ①: match {text:设置, class:CheckBox} — the 设置 node
        // satisfies text but not class (it is a TextView), so the full
        // match misses and near_candidates must surface it: the AI can
        // tell a miswritten selector apart from a truly absent element.
        // A fully-matching state check carries no near_candidates.
        let call = |expect: Value, id: u32| {
            json!({"jsonrpc":"2.0","id":id,"method":"tools/call",
                   "params":{"name":"verify_after","arguments":{
                       "action":{"tool":"tap","args":{"x":1,"y":2}},
                       "settle_ms":10,
                       "expect":expect}}})
            .to_string()
        };
        let resps = serve_once(
            &[
                call(
                    json!({"state":{"match":{"text":"设置","class":"CheckBox"},
                                     "checked":true}}),
                    1,
                ),
                call(json!({"state":{"match":{"text":"设置"},"checked":true}}), 2),
            ]
            .join("\n"),
        );
        let body = |i: usize| -> Value {
            serde_json::from_str(resps[i]["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap()
        };
        let c0 = body(0);
        assert_eq!(c0["checks"][0]["found"], false, "{c0}");
        let nc = c0["checks"][0]["near_candidates"]
            .as_array()
            .expect("near_candidates missing on found=false");
        assert!(
            nc.iter()
                .any(|e| e["text"] == "设置" && e["class"] == "TextView"),
            "partial-match element must surface: {nc:?}"
        );
        assert!(nc.len() <= 2, "capped at 2: {nc:?}");
        let c1 = body(1);
        assert_eq!(c1["checks"][0]["found"], true, "{c1}");
        assert!(
            c1["checks"][0].get("near_candidates").is_none(),
            "found carries no candidates: {c1}"
        );
    }

    #[test]
    fn select_device_rebinds_and_invalidates_snapshot() {
        // describe fills the snapshot on fake0; select_device(fake1)
        // must report the switch + cleared state, and a tap_index before
        // any re-observe must fail loudly (no silent cross-device tap).
        let addr = spawn_fake();
        let mut out = Vec::new();
        run(
            std::io::Cursor::new(
                [
                    r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"describe_screen","arguments":{}}}"#,
                    r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"select_device","arguments":{"serial":"fake1"}}}"#,
                    r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"tap_index","arguments":{"i":0}}}"#,
                ]
                .join("\n")
                .into_bytes(),
            ),
            &mut out,
            Some("fake0".to_string()),
            move |_se: &str| {
                Device::with_transport(TestAdb::default(), "fake1")
                    .session_opts(Some(addr.port()), "pilotdroid_agent")
                    .map_err(Into::into)
            },
            || Ok(vec![
                ("fake0".to_string(), "device".to_string()),
                ("fake1".to_string(), "device".to_string()),
            ]),
            || Ok(TestAdb::default()),
        )
        .unwrap();
        let resps: Vec<Value> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        // switch response: switched, provenance, invalidation report
        let sw = resps[1]["result"]["content"][0]["text"].as_str().unwrap();
        let swj: Value = serde_json::from_str(sw).unwrap();
        assert_eq!(swj["switched"], true, "got {sw}");
        assert_eq!(swj["switched_from"], "fake0", "got {sw}");
        assert_eq!(swj["serial"], "fake1", "got {sw}");
        assert_eq!(swj["cleared"]["snapshot"], true, "got {sw}");
        assert_eq!(swj["agentVer"], "9.9.9-fake", "got {sw}");
        // consuming pre-switch indexes without re-observing: loud error
        assert_eq!(resps[2]["result"]["isError"], true);
        let text = resps[2]["result"]["content"][0]["text"].as_str().unwrap();
        assert!(
            text.contains("no element snapshot"),
            "expected re-observe error after switch, got {text}"
        );
    }

    #[test]
    fn parse_packages_strict_shape() {
        // absent → None (no filter)
        assert_eq!(parse_packages(&json!({})).unwrap(), None);
        // proper array passes through
        assert_eq!(
            parse_packages(&json!({"packages": ["com.a", "com.b"]})).unwrap(),
            Some(vec!["com.a".to_string(), "com.b".to_string()])
        );
        // string instead of array → explicit error (never silent no-filter)
        assert!(parse_packages(&json!({"packages": "com.a"})).is_err());
        // non-string element → explicit error
        assert!(parse_packages(&json!({"packages": ["com.a", 42]})).is_err());
        // empty array is an explicit empty filter, not None
        assert_eq!(
            parse_packages(&json!({"packages": []})).unwrap(),
            Some(vec![])
        );
    }

    #[test]
    fn usage_window_days_default_and_validation() {
        // default: 7-day lookback ending now
        let (b, e) = usage_window(&json!({})).unwrap();
        assert_eq!(e - b, 7 * 86_400_000, "default window must be exactly 7d");
        // days honored
        let (b, e) = usage_window(&json!({"days": 3})).unwrap();
        assert_eq!(e - b, 3 * 86_400_000);
        // explicit begin/end wins over days
        let (b, e) = usage_window(&json!({"days": 5, "begin_ms": 1000, "end_ms": 2000})).unwrap();
        assert_eq!((b, e), (1000, 2000));
        // days out of range refused — wide windows deepen the retention lie
        for bad in [0, 31, -1] {
            assert!(usage_window(&json!({"days": bad})).is_err(), "days={bad}");
        }
        // half-specified range refused
        assert!(usage_window(&json!({"begin_ms": 1000})).is_err());
        assert!(usage_window(&json!({"end_ms": 1000})).is_err());
        // inverted range refused
        assert!(usage_window(&json!({"begin_ms": 2000, "end_ms": 2000})).is_err());
        assert!(usage_window(&json!({"begin_ms": 3000, "end_ms": 2000})).is_err());
    }

    #[test]
    fn usage_ack_wire_shape_roundtrip() {
        // pin the proto contract the MCP response passes through verbatim:
        // -1 sentinels survive, earliest_data_ms nullable, partial honored
        let ack = pilotdroid_proto::payload::UsageStatsAck {
            source: "api".into(),
            partial: true,
            earliest_data_ms: None,
            begin_ms: 100,
            end_ms: 200,
            entries: vec![pilotdroid_proto::payload::UsageEntry {
                package: "com.x".into(),
                bucket_first_ms: 100,
                bucket_last_ms: 199,
                foreground_ms: 42,
                visible_ms: -1,
                launch_count: -1,
                last_time_used: 150,
            }],
        };
        let v = serde_json::to_value(&ack).unwrap();
        assert_eq!(v["partial"], true);
        assert_eq!(v["source"], "api");
        assert!(v["earliest_data_ms"].is_null());
        assert_eq!(v["entries"][0]["visible_ms"], -1);
        assert_eq!(v["entries"][0]["launch_count"], -1);
        assert_eq!(v["entries"][0]["foreground_ms"], 42);
    }

    #[test]
    fn select_device_reverts_on_connect_failure() {
        let addr = spawn_fake();
        let mut out = Vec::new();
        run(
            std::io::Cursor::new(
                [
                    r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"tap","arguments":{"x":1,"y":2}}}"#,
                    r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"select_device","arguments":{"serial":"bad0"}}}"#,
                ]
                .join("\n")
                .into_bytes(),
            ),
            &mut out,
            Some("fake0".to_string()),
            move |se: &str| {
                if se == "bad0" {
                    anyhow::bail!("device offline");
                }
                Device::with_transport(TestAdb::default(), se.to_string())
                    .session_opts(Some(addr.port()), "pilotdroid_agent")
                    .map_err(Into::into)
            },
            || Ok(vec![("fake0".to_string(), "device".to_string())]),
            || Ok(TestAdb::default()),
        )
        .unwrap();
        let resps: Vec<Value> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(resps[1]["result"]["isError"], true);
        let text = resps[1]["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("still on fake0"), "got {text}");
        assert!(text.contains("device offline"), "got {text}");
    }

    #[test]
    fn unbound_start_refuses_device_tools_but_selects() {
        // Unbound spawn (no initial serial — zero/multiple devices at
        // spawn): list_devices/select_device stay live, every other tool
        // fails with guidance instead of the process never starting.
        let addr = spawn_fake();
        let mut out = Vec::new();
        run(
            std::io::Cursor::new(
                [
                    r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}"#,
                    r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"tap","arguments":{"x":1,"y":2}}}"#,
                    r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_devices","arguments":{}}}"#,
                    r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"select_device","arguments":{"serial":"fake1"}}}"#,
                    r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"tap","arguments":{"x":1,"y":2}}}"#,
                ]
                .join("\n")
                .into_bytes(),
            ),
            &mut out,
            None,
            move |se: &str| {
                Device::with_transport(TestAdb::default(), se.to_string())
                    .session_opts(Some(addr.port()), "pilotdroid_agent")
                    .map_err(Into::into)
            },
            || Ok(vec![
                ("fake0".to_string(), "device".to_string()),
                ("fake1".to_string(), "device".to_string()),
            ]),
            || Ok(TestAdb::default()),
        )
        .unwrap();
        let resps: Vec<Value> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        // handshake survives with null agentVer
        assert!(resps[0]["result"]["serverInfo"]["agentVer"].is_null());
        // device tool before binding: guided refusal, not a crash
        assert_eq!(resps[1]["result"]["isError"], true);
        let text = resps[1]["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("no device selected"), "got {text}");
        assert!(text.contains("select_device"), "got {text}");
        // list_devices works, current is null
        let ld = resps[2]["result"]["content"][0]["text"].as_str().unwrap();
        let ldj: Value = serde_json::from_str(ld).unwrap();
        assert!(ldj["current"].is_null(), "got {ld}");
        assert_eq!(ldj["devices"].as_array().unwrap().len(), 2);
        // select_device binds from unbound: switched, no provenance
        let sw = resps[3]["result"]["content"][0]["text"].as_str().unwrap();
        let swj: Value = serde_json::from_str(sw).unwrap();
        assert_eq!(swj["switched"], true, "got {sw}");
        assert!(swj["switched_from"].is_null(), "got {sw}");
        // post-bind device tool works
        assert_ne!(resps[4]["result"]["isError"], true);
    }

    #[test]
    fn unbound_select_failure_stays_unbound() {
        let mut out = Vec::new();
        run(
            std::io::Cursor::new(
                [
                    r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"select_device","arguments":{"serial":"bad0"}}}"#,
                    r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"tap","arguments":{"x":1,"y":2}}}"#,
                ]
                .join("\n")
                .into_bytes(),
            ),
            &mut out,
            None,
            |se: &str| -> Result<Session<TestAdb>> {
                anyhow::ensure!(se != "bad0", "device offline");
                unreachable!("only bad0 is ever dialed")
            },
            || Ok(vec![]),
            || Ok(TestAdb::default()),
        )
        .unwrap();
        let resps: Vec<Value> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        let text = resps[0]["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("still unbound"), "got {text}");
        // still unbound afterwards — guided refusal, not stale binding
        let text2 = resps[1]["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text2.contains("no device selected"), "got {text2}");
    }

    #[test]
    fn list_devices_is_device_free() {
        // First call, no session yet — must answer from adb directly.
        let resps = serve_once(
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"list_devices","arguments":{}}}"#,
        );
        let text = resps[0]["result"]["content"][0]["text"].as_str().unwrap();
        let j: Value = serde_json::from_str(text).unwrap();
        assert_eq!(j["current"], "fake0", "got {text}");
        assert_eq!(j["devices"][0]["serial"], "fake0", "got {text}");
    }

    #[test]
    fn snapshot_serial_mismatch_errors_loudly() {
        // Defense-in-depth below the select_device clearing: a snapshot
        // tuple carrying another device's serial must never validate,
        // even if some future path forgets to clear on switch.
        let addr = spawn_fake();
        let mut s = Device::with_transport(TestAdb::default(), "fake0")
            .session_opts(Some(addr.port()), "pilotdroid_agent")
            .unwrap();
        let snap: Snap = (
            vec![],
            0,
            None,
            "list_elements",
            "some-other-device".to_string(),
        );
        let err = check_snapshot(&mut s, &snap, None).unwrap_err();
        assert!(
            format!("{err}").contains("belongs to device"),
            "expected device-mismatch error, got {err}"
        );
    }

    #[test]
    fn dead_conn_self_heals_next_call() {
        // The fake kills conn 1 right after HELLO (a newer conn took over
        // — ADR-007). Call 1 hits EOF mid-op → Session::with_client runs
        // the recovery ladder and replays it transparently (t14 session
        // watchdog / atx-agent semantics) — the caller never sees the
        // crash; call 2 continues on the healed conn.
        let addr = spawn_fake_kill_first();
        let mut out = Vec::new();
        run(
            std::io::Cursor::new(
                [
                    r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"tap","arguments":{"x":1,"y":2}}}"#,
                    r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"tap","arguments":{"x":3,"y":4}}}"#,
                ]
                .join("\n")
                .into_bytes(),
            ),
            &mut out,
            Some("fake0".to_string()),
            // fresh transport per connect — exercises the reconnect path
            move |_se: &str| {
                Device::with_transport(TestAdb::default(), "fake0")
                    .session_opts(Some(addr.port()), "pilotdroid_agent")
                    .map_err(Into::into)
            },
            || Ok(vec![("fake0".to_string(), "device".to_string())]),
            || Ok(TestAdb::default()),
        )
        .unwrap();
        let lines: Vec<Value> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        // The transparent recovery surfaces as a session_recovered
        // notification on stdout — id-less, interleaved with responses.
        let notes: Vec<&Value> = lines
            .iter()
            .filter(|v| v["method"].as_str() == Some("notifications/pilotdroid/session_recovered"))
            .collect();
        assert_eq!(notes.len(), 1, "recovery must notify: {lines:?}");
        assert_eq!(notes[0]["params"]["generation"], 1);
        assert_eq!(notes[0]["params"]["stale_watchers"], 0);
        let resps: Vec<&Value> = lines.iter().filter(|v| v["id"].is_u64()).collect();
        assert_eq!(resps.len(), 2);
        for (i, r) in resps.iter().enumerate() {
            assert_eq!(
                r["result"]["isError"], false,
                "call {i} should succeed via transparent recovery: {r}"
            );
            let text = r["result"]["content"][0]["text"].as_str().unwrap();
            assert!(
                text.contains("\"ok\":true") || text.contains("ok"),
                "call {i} got {text}"
            );
        }
    }

    #[test]
    fn unknown_method_and_bad_json_errors() {
        let resps = serve_once(
            &[
                "not json at all",
                r#"{"jsonrpc":"2.0","id":9,"method":"bogus/method"}"#,
            ]
            .join("\n"),
        );
        assert_eq!(resps[0]["error"]["code"], -32700);
        assert_eq!(resps[1]["error"]["code"], -32601);
        assert_eq!(resps[1]["id"], 9);
    }

    #[test]
    fn stdout_carries_only_json_lines() {
        // stdout purity: every line must be a complete JSON object — agent
        // callers parse stdout byte-for-byte; banners/logs are stderr-only.
        let addr = spawn_fake();
        let mut adb = Some(TestAdb::default());
        let mut out = Vec::new();
        run(
            BufReader::new(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#.as_bytes()),
            &mut out,
            Some("fake0".to_string()),
            move |_se: &str| {
                Device::with_transport(adb.take().unwrap(), "fake0")
                    .session_opts(Some(addr.port()), "pilotdroid_agent")
                    .map_err(Into::into)
            },
            || Ok(vec![("fake0".to_string(), "device".to_string())]),
            || Ok(TestAdb::default()),
        )
        .unwrap();
        for line in String::from_utf8(out).unwrap().lines() {
            assert!(line.starts_with('{'), "non-JSON on stdout: {line}");
            serde_json::from_str::<Value>(line).unwrap();
        }
    }

    #[test]
    fn b64_roundtrip_shape() {
        // spot-check encoder against RFC 4648 vectors.
        assert_eq!(b64(b""), "");
        assert_eq!(b64(b"f"), "Zg==");
        assert_eq!(b64(b"fo"), "Zm8=");
        assert_eq!(b64(b"foo"), "Zm9v");
        assert_eq!(b64(b"fooba"), "Zm9vYmE=");
        assert_eq!(b64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn toast_event_arrives_as_notification() {
        // Agent ≥0.7.1 pushes {type:"toast"} on the same ui_event slot
        // as WATCH_HIT; while a push watcher keeps the demux polling,
        // it must surface as notifications/pilotdroid/toast (not fail
        // the WatchHit decode that made the demux stop on t15's media).
        let addr = spawn_fake_toast();
        let resps = serve_once_at(
            &json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                    "params":{"name":"watch_arm","arguments":{"text":"OK","push":true}}})
            .to_string(),
            addr,
        );
        assert_eq!(resps[0]["result"]["isError"], false);
        let notes: Vec<&Value> = resps
            .iter()
            .filter(|v| v["method"].as_str() == Some("notifications/pilotdroid/toast"))
            .collect();
        assert_eq!(notes.len(), 1, "expected toast notification: {resps:?}");
        assert_eq!(notes[0]["params"]["type"], "toast");
        assert_eq!(notes[0]["params"]["pkg"], "com.x");
        assert_eq!(notes[0]["params"]["text"][0], "hi toast");
    }

    #[test]
    fn armed_watchers_rearmed_on_recovery_epoch() {
        // Watch ids are agent-allocated and restart at 1 after a crash:
        // armed={1,2} pre-crash → recovery → the epoch check re-arms both
        // rules on the new agent (fresh ids {1,2} again), notifies the
        // client via session_recovered, then the explicit arm gets id 3.
        // EOF cleanup disarms exactly the live watchers on conn2 (3) —
        // no stale disarm leaks, and the re-armed rules stay tracked.
        let (addr, disarms) = spawn_fake_revive(2);
        let arm = |id: u64| {
            json!({"jsonrpc":"2.0","id":id,"method":"tools/call",
                   "params":{"name":"watch_arm","arguments":{"text":"OK","push":true}}})
            .to_string()
        };
        let resps = serve_once_at(
            &[
                arm(1),
                arm(2),
                // conn dies here; the dump triggers transparent recovery
                r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"dump","arguments":{}}}"#
                    .to_string(),
                arm(4),
            ]
            .join("\n"),
            addr,
        );
        let notes: Vec<&Value> = resps
            .iter()
            .filter(|v| v["method"].as_str() == Some("notifications/pilotdroid/session_recovered"))
            .collect();
        let resps: Vec<&Value> = resps.iter().filter(|v| v["id"].is_u64()).collect();
        assert_eq!(resps[0]["result"]["isError"], false);
        assert_eq!(resps[1]["result"]["isError"], false);
        // Post-recovery dump must succeed transparently.
        assert_eq!(
            resps[2]["result"]["isError"], false,
            "dump after recovery: {resps:?}"
        );
        assert_eq!(resps[3]["result"]["isError"], false);
        assert_eq!(notes.len(), 1, "session_recovered must fire: {resps:?}");
        assert_eq!(notes[0]["params"]["generation"], 1);
        assert_eq!(notes[0]["params"]["stale_watchers"], 2);
        assert_eq!(notes[0]["params"]["rearmed"], 2);
        assert_eq!(notes[0]["params"]["rearm_failed"], 0);
        let counts = disarms.lock().unwrap();
        assert!(
            counts.len() >= 2,
            "recovery should have opened a second conn: {counts:?}"
        );
        assert_eq!(
            counts[1], 3,
            "conn2 disarms = 2 re-armed + 1 explicitly armed: {counts:?}"
        );
    }

    /// Stream-capable fake: control serves WatchArm/Disarm/StreamCtrl;
    /// media conn #1 (the watch_attach pre-attach) is held, conn #2 (the
    /// stream reader) gets FRAME/WATCH_HIT/FRAME/TOAST/FRAME — the hit
    /// and toast interleave into the frame stream the way the real
    /// agent interleaves ui_events on ch=1.
    fn spawn_fake_stream_hit() -> SocketAddr {
        let (ctrl, media, addr) = watch_pair();
        let disarms = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        watch_ctrl(ctrl, disarms);
        thread::spawn(move || {
            let mut held = Vec::new();
            let mut n = 0usize;
            while let Ok((mut msock, _)) = media.accept() {
                n += 1;
                if n < 2 {
                    held.push(msock);
                    continue;
                }
                thread::spawn(move || {
                    let frame = |seq: u32| {
                        Frame::new(
                            Channel::Media,
                            MediaType::Frame as u16,
                            flags::STREAM_MORE,
                            seq,
                            encode(&MediaFrame {
                                format: "jpeg".into(),
                                w: 2,
                                h: 2,
                                ts_ns: seq as u64,
                                take_ns: None,
                                enc_ns: None,
                                dropped: 0,
                                data: vec![seq as u8].into(),
                            })
                            .unwrap(),
                        )
                    };
                    let ui = |p: Vec<u8>| Frame::new(Channel::Media, MSG_WATCH_HIT, 0, 0, p);
                    let hit = ui(encode(&WatchHit {
                        watch_id: 1,
                        matched: true,
                        waited_ms: 5,
                        action_ok: Some(true),
                        node: None,
                    })
                    .unwrap());
                    let toast = ui(encode(&pilotdroid_proto::payload::ToastEvent {
                        r#type: "toast".into(),
                        pkg: "com.x".into(),
                        has_parcel: false,
                        text: vec!["mid-stream".into()],
                    })
                    .unwrap());
                    for f in [frame(1), hit, frame(2), toast, frame(3)] {
                        if f.write_to(&mut msock).is_err() {
                            return;
                        }
                    }
                    thread::sleep(Duration::from_secs(5));
                });
            }
        });
        addr
    }

    #[test]
    fn stashed_hit_and_toast_push_during_stream() {
        // Frames and ui_events share ch=1: while a frame stream is
        // active, recv_event sorts the interleaved hit/toast into the
        // session stash — the serve drain then pushes them as
        // notifications mid-stream (no pull, no wait for stream_stop).
        let addr = spawn_fake_stream_hit();
        let resps = serve_once_at(
            &[
                json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                       "params":{"name":"watch_arm","arguments":{"text":"OK","push":true}}})
                .to_string(),
                r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"stream_start","arguments":{"fps":5,"scale":0.5}}}"#.to_string(),
                r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"stream_read","arguments":{"n":3}}}"#.to_string(),
                r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"stream_stop","arguments":{}}}"#.to_string(),
            ]
            .join("\n"),
            addr,
        );
        // stream_read returned 3 frames with the hit/toast stashed.
        let text = resps[2]["result"]["content"][0]["text"].as_str().unwrap();
        assert_eq!(resps[2]["result"]["isError"], false, "stream_read: {text}");
        let hits: Vec<&Value> = resps
            .iter()
            .filter(|v| v["method"].as_str() == Some("notifications/pilotdroid/watch_hit"))
            .collect();
        assert_eq!(hits.len(), 1, "stashed hit must push mid-stream: {resps:?}");
        assert_eq!(hits[0]["params"]["watch_id"], 1);
        let toasts: Vec<&Value> = resps
            .iter()
            .filter(|v| v["method"].as_str() == Some("notifications/pilotdroid/toast"))
            .collect();
        assert_eq!(
            toasts.len(),
            1,
            "stashed toast must push mid-stream: {resps:?}"
        );
        assert_eq!(toasts[0]["params"]["text"][0], "mid-stream");
    }

    #[test]
    fn stale_watch_disarm_not_forwarded() {
        // watch_id 99 was never armed — forwarding it would let a stale
        // id kill a coincidentally re-allocated live watcher after a
        // recovery (t5 nit (a)). Unknown ids return disarmed:false
        // locally and never reach the agent; id 1 disarms normally.
        let (addr, disarms) = spawn_fake_watch(vec![]);
        let resps = serve_once_at(
            &[
                json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                       "params":{"name":"watch_arm","arguments":{"text":"OK"}}})
                .to_string(),
                r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"watch_disarm","arguments":{"watch_id":99}}}"#.to_string(),
                r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"watch_disarm","arguments":{"watch_id":1}}}"#.to_string(),
            ]
            .join("\n"),
            addr,
        );
        let text99 = resps[1]["result"]["content"][0]["text"].as_str().unwrap();
        let text1 = resps[2]["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text99.contains("\"disarmed\":false"), "stale id: {text99}");
        assert!(text1.contains("\"disarmed\":true"), "live id: {text1}");
        // EOF cleanup also ran — total forwarded disarms must be exactly
        // 1 (the known watcher); the stale id never reached the fake.
        for _ in 0..40 {
            if disarms.load(std::sync::atomic::Ordering::SeqCst) >= 1 {
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        assert_eq!(disarms.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[test]
    fn swipe_points_both_shapes_and_validation() {
        // array-of-pairs shape
        let resps = serve_once(
            &json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                    "params":{"name":"swipe_points","arguments":{"points":[[100,1000],[100,500],[100,1000]],"duration_ms":600}}})
                .to_string(),
        );
        let ok = resps[0]["result"]["content"][0]["text"].as_str().unwrap();
        assert!(ok.contains("\"ok\":true"), "pair shape must inject: {ok}");

        // object shape
        let resps = serve_once(
            &json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                    "params":{"name":"swipe_points","arguments":{"points":[{"x":100,"y":1000},{"x":100,"y":500}]}}})
                .to_string(),
        );
        let ok = resps[0]["result"]["content"][0]["text"].as_str().unwrap();
        assert!(ok.contains("\"ok\":true"), "object shape must inject: {ok}");

        // single point — client-side degenerate rejection must surface
        let resps = serve_once(
            &json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                    "params":{"name":"swipe_points","arguments":{"points":[[100,100]]}}})
            .to_string(),
        );
        let err = resps[0]["result"]["content"][0]["text"].as_str().unwrap();
        assert!(
            err.contains(">= 2 waypoints"),
            "single point must error: {err}"
        );

        // missing points arg entirely
        let resps = serve_once(
            &json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                    "params":{"name":"swipe_points","arguments":{}}})
            .to_string(),
        );
        let err = resps[0]["result"]["content"][0]["text"].as_str().unwrap();
        assert!(
            err.contains("needs points array"),
            "missing points must error: {err}"
        );

        // zero-length path (same point twice)
        let resps = serve_once(
            &json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                    "params":{"name":"swipe_points","arguments":{"points":[[100,100],[100,100]]}}})
            .to_string(),
        );
        let err = resps[0]["result"]["content"][0]["text"].as_str().unwrap();
        assert!(err.contains("zero length"), "zero-length must error: {err}");
    }

    #[test]
    fn app_mgmt_validation_and_injection_rejection() {
        // missing pkg
        let resps = serve_once(
            &json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                    "params":{"name":"app_uninstall","arguments":{}}})
            .to_string(),
        );
        let err = resps[0]["result"]["content"][0]["text"].as_str().unwrap();
        assert!(err.contains("needs pkg"), "missing pkg must error: {err}");

        // shell-injection-shaped pkg must be rejected BEFORE reaching pm —
        // the error must be the package-validation one, never a pm result
        for tool in ["app_uninstall", "app_clear"] {
            let resps = serve_once(
                &json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                        "params":{"name":tool,"arguments":{"pkg":"x;rm -rf /sdcard"}}})
                .to_string(),
            );
            let err = resps[0]["result"]["content"][0]["text"].as_str().unwrap();
            assert!(
                err.contains("invalid package name"),
                "{tool} must reject injection-shaped pkg: {err}"
            );
        }

        // missing path for install
        let resps = serve_once(
            &json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                    "params":{"name":"app_install","arguments":{}}})
            .to_string(),
        );
        let err = resps[0]["result"]["content"][0]["text"].as_str().unwrap();
        assert!(err.contains("needs path"), "missing path must error: {err}");

        // nonexistent apk path → the host-side not-found error
        let resps = serve_once(
            &json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                    "params":{"name":"app_install","arguments":{"path":"/nonexistent/x.apk"}}})
            .to_string(),
        );
        let err = resps[0]["result"]["content"][0]["text"].as_str().unwrap();
        assert!(
            err.contains("apk not found"),
            "missing apk must error: {err}"
        );
    }

    #[test]
    fn tools_list_carries_u2_p1_additions() {
        let resps = serve_once(
            &json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}).to_string(),
        );
        let text = serde_json::to_string(&resps[0]).unwrap();
        for name in ["swipe_points", "app_install", "app_uninstall", "app_clear"] {
            assert!(text.contains(name), "tools/list missing {name}");
        }
    }

    // ---- push/pull (adb sync, agent-free) --------------------------------

    /// Temp host file with `content`, returning the dir guard + path.
    fn host_tmp_file(name: &str, content: &[u8]) -> (std::path::PathBuf, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("pilotdroid-synctest-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        std::fs::write(&p, content).unwrap();
        (dir, p)
    }

    fn body_text(resp: &Value) -> &str {
        resp["result"]["content"][0]["text"].as_str().unwrap()
    }

    #[test]
    fn push_happy_path_reports_bytes_and_lands_on_device() {
        // unicode+space paths are legal sync input — must pass validation
        // and transfer verbatim (valid_shell_token would have rejected
        // them; valid_sync_path must not).
        let (_dir, local) = host_tmp_file("推送 文件.txt", "你好sync".as_bytes());
        let resps = serve_once(
            &json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                    "params":{"name":"push","arguments":{
                        "local": local.to_string_lossy(),
                        "remote": "/sdcard/我的 文件.txt"}}})
            .to_string(),
        );
        assert_eq!(resps[0]["result"]["isError"], false, "{resps:?}");
        let body: Value = serde_json::from_str(body_text(&resps[0])).unwrap();
        assert_eq!(body["ok"], true);
        assert_eq!(body["bytes"], "你好sync".len() as u64);
        assert_eq!(body["remote"], "/sdcard/我的 文件.txt");
        assert_eq!(body["serial"], "fake0");
    }

    #[test]
    fn push_content_lands_verbatim_in_device_fs() {
        // full binary byte range through the fake sync transport — the
        // virtual fs must hold the bytes exactly as read from the host.
        let payload: Vec<u8> = (0u8..=255).collect();
        let (_dir, local) = host_tmp_file("bin.dat", &payload);
        let (resps, files) = serve_once_fs(
            &json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                    "params":{"name":"push","arguments":{
                        "local": local.to_string_lossy(),
                        "remote": "/data/local/tmp/bin.dat"}}})
            .to_string(),
            spawn_fake(),
        );
        assert_eq!(resps[0]["result"]["isError"], false, "{resps:?}");
        assert_eq!(
            files.borrow().get("/data/local/tmp/bin.dat"),
            Some(&payload),
            "pushed bytes must land verbatim in the device fs"
        );
    }

    #[test]
    fn pull_happy_path_and_dir_basename_semantics() {
        // seed the virtual fs via push, then pull into an existing dir:
        // adb semantics = written inside it under the remote basename.
        let payload = b"roundtrip-payload".to_vec();
        let (_dir, local) = host_tmp_file("seed.bin", &payload);
        let outdir = std::env::temp_dir().join(format!("pilotdroid-pd-{}", std::process::id()));
        std::fs::create_dir_all(&outdir).unwrap();
        let (resps, _files) = serve_once_fs(
            &[
                json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                       "params":{"name":"push","arguments":{
                           "local": local.to_string_lossy(),
                           "remote": "/sdcard/seed.bin"}}})
                .to_string(),
                json!({"jsonrpc":"2.0","id":2,"method":"tools/call",
                       "params":{"name":"pull","arguments":{
                           "remote": "/sdcard/seed.bin",
                           "local": outdir.to_string_lossy()}}})
                .to_string(),
            ]
            .join("\n"),
            spawn_fake(),
        );
        assert_eq!(resps[0]["result"]["isError"], false, "{resps:?}");
        assert_eq!(resps[1]["result"]["isError"], false, "{resps:?}");
        let body: Value = serde_json::from_str(body_text(&resps[1])).unwrap();
        assert_eq!(body["ok"], true);
        assert_eq!(body["bytes"], payload.len() as u64);
        let landed = outdir.join("seed.bin");
        assert_eq!(body["local"], landed.to_string_lossy().as_ref());
        assert_eq!(std::fs::read(&landed).unwrap(), payload);
    }

    #[test]
    fn push_missing_local_is_honest_error() {
        let resps = serve_once(
            &json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                    "params":{"name":"push","arguments":{
                        "local":"/nonexistent/definitely-missing.bin",
                        "remote":"/sdcard/x.bin"}}})
            .to_string(),
        );
        assert_eq!(resps[0]["result"]["isError"], true);
        let err = body_text(&resps[0]);
        assert!(
            err.contains("not readable") || err.contains("not found") || err.contains("No such"),
            "missing local must surface an honest io error, got: {err}"
        );
    }

    #[test]
    fn pull_missing_remote_surfaces_adb_error() {
        // nothing seeded into the virtual fs — the fake's sync FAIL shape
        // must reach the client verbatim (never wrapped as success).
        let dir = std::env::temp_dir();
        let resps = serve_once(
            &json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                    "params":{"name":"pull","arguments":{
                        "remote":"/sdcard/never-pushed.bin",
                        "local": dir.join("out.bin").to_string_lossy()}}})
            .to_string(),
        );
        assert_eq!(resps[0]["result"]["isError"], true);
        let err = body_text(&resps[0]);
        assert!(
            err.contains("does not exist"),
            "adb-layer failure must surface verbatim, got: {err}"
        );
    }

    #[test]
    fn push_pull_reject_nul_and_control_paths() {
        // NUL breaks sync frame semantics; ESC/control chars are a log/
        // terminal-escape injection surface — rejected by valid_sync_path
        // BEFORE any transport work. Space/unicode stay legal (covered
        // by the happy-path test).
        for (tool, args) in [
            ("push", json!({"local":"/tmp/x","remote":"/sdcard/a\0b"})),
            (
                "push",
                json!({"local":"/tmp/a\u{1b}[31m","remote":"/sdcard/x"}),
            ),
            ("pull", json!({"remote":"/sdcard/a\nb","local":"/tmp/x"})),
        ] {
            let resps = serve_once(
                &json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                        "params":{"name":tool,"arguments":args}})
                .to_string(),
            );
            assert_eq!(resps[0]["result"]["isError"], true, "{tool} {args}");
            let err = body_text(&resps[0]);
            assert!(
                err.contains("unsafe sync path"),
                "{tool} must reject via valid_sync_path, got: {err}"
            );
        }
    }

    #[test]
    fn push_pull_require_bound_device() {
        // unbound serve: push/pull fail with the same guided refusal as
        // every other serial-bound tool — they are device-scope but NOT
        // device-free (unlike list_devices).
        let addr = spawn_fake();
        let mut out = Vec::new();
        run(
            std::io::Cursor::new(
                [
                    r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"push","arguments":{"local":"/tmp/x","remote":"/sdcard/x"}}}"#,
                    r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"pull","arguments":{"remote":"/sdcard/x","local":"/tmp/y"}}}"#,
                ]
                .join("\n")
                .into_bytes(),
            ),
            &mut out,
            None,
            move |se: &str| {
                Device::with_transport(TestAdb::default(), se.to_string())
                    .session_opts(Some(addr.port()), "pilotdroid_agent")
                    .map_err(Into::into)
            },
            || Ok(vec![("fake0".to_string(), "device".to_string())]),
            || Ok(TestAdb::default()),
        )
        .unwrap();
        let resps: Vec<Value> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        for r in &resps {
            assert_eq!(r["result"]["isError"], true, "{r}");
            let text = r["result"]["content"][0]["text"].as_str().unwrap();
            assert!(text.contains("no device selected"), "got {text}");
            assert!(text.contains("select_device"), "got {text}");
        }
    }

    #[test]
    fn push_pull_need_no_agent_conn() {
        // Architectural pin: sync tools must work when the agent conn
        // CANNOT be established (connect always fails) — they are pure
        // adb and must never pay for a session.
        let (_dir, local) = host_tmp_file("noagent.bin", b"x");
        let mut out = Vec::new();
        run(
            std::io::Cursor::new(
                json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                       "params":{"name":"push","arguments":{
                           "local": local.to_string_lossy(),
                           "remote": "/sdcard/noagent.bin"}}})
                .to_string()
                .into_bytes(),
            ),
            &mut out,
            Some("fake0".to_string()),
            |_se: &str| -> Result<Session<TestAdb>> {
                anyhow::bail!("agent totally dead — must not matter for push/pull")
            },
            || Ok(vec![("fake0".to_string(), "device".to_string())]),
            || Ok(TestAdb::default()),
        )
        .unwrap();
        let resps: Vec<Value> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(
            resps[0]["result"]["isError"], false,
            "push must succeed with a dead agent: {resps:?}"
        );
    }

    #[test]
    fn tools_list_carries_push_pull() {
        let resps = serve_once(
            &json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}).to_string(),
        );
        let text = serde_json::to_string(&resps[0]).unwrap();
        for name in ["\"push\"", "\"pull\""] {
            assert!(text.contains(name), "tools/list missing {name}");
        }
        // sync protocol honesty must be in the description clients read
        assert!(
            text.contains("adb sync binary"),
            "push/pull descriptions must document the no-shell sync protocol"
        );
    }

    // ---- W5 ③ OCR conf injection (hermetic shadow sidecar) ---------------

    /// Canned sidecar protocol implementation: fast mode answers one
    /// high-conf block (START 0.99) + one low-conf block (PLAY 0.52),
    /// quality mode only the high-conf one — every conf-sensitive
    /// branch reachable without real rapidocr. Block coords sit below
    /// every FAKE_DUMP node (y>190) so both fuse as ocr_only elements.
    const SHADOW_SIDECAR_PY: &str = r#"
import json, sys
print(json.dumps({"ready": True}), flush=True)
for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    try:
        req = json.loads(line)
    except Exception:
        continue
    items = [{"text": "START", "x0": 20, "y0": 300, "x1": 110, "y1": 336, "conf": 0.99}]
    if req.get("mode", "fast") != "quality":
        items.append({"text": "PLAY", "x0": 20, "y0": 360, "x1": 100, "y1": 396, "conf": 0.52})
    print(json.dumps({"items": items, "latency_ms": 3}), flush=True)
"#;

    /// Hermetic OCR conf injection: shadow `pilotdroid.ocrsidecar` on
    /// PYTHONPATH (ahead of site-packages, so the real — possibly
    /// absent — rapidocr never matters). Idempotent and race-benign:
    /// every writer stores the same bytes and the same env value.
    /// Returns false when python3 itself is missing — callers skip,
    /// CI without python3 degrades instead of failing.
    fn shadow_ocr_sidecar() -> bool {
        if std::process::Command::new("python3")
            .arg("--version")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_err()
        {
            return false;
        }
        let dir = std::env::temp_dir().join("pilotdroid-test-shadow-ocr");
        let pkg = dir.join("pilotdroid");
        std::fs::create_dir_all(&pkg).unwrap();
        std::fs::write(pkg.join("__init__.py"), "").unwrap();
        std::fs::write(pkg.join("ocrsidecar.py"), SHADOW_SIDECAR_PY).unwrap();
        std::env::set_var("PYTHONPATH", &dir);
        true
    }

    #[test]
    fn tap_text_ocr_low_conf_hit_carries_note() {
        // W5 ③: PLAY matches at conf 0.52 (< 0.85 watermark) — the
        // result must carry confidence_note spelling out the quality
        // escape; START at 0.99 stays silent (no tax on confident hits).
        if !shadow_ocr_sidecar() {
            eprintln!("python3 missing — skipping shadow-sidecar test");
            return;
        }
        let call = |text: &str, id: u32| {
            json!({"jsonrpc":"2.0","id":id,"method":"tools/call",
                   "params":{"name":"tap_text","arguments":{
                       "text":text,"ocr":true}}})
            .to_string()
        };
        let resps = serve_once(&[call("PLAY", 1), call("START", 2)].join("\n"));
        let body = |i: usize| -> Value {
            serde_json::from_str(resps[i]["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap()
        };
        let b0 = body(0);
        assert_eq!(resps[0]["result"]["isError"], false, "{b0}");
        let note = b0["confidence_note"]
            .as_str()
            .expect("low-conf hit must carry confidence_note");
        assert!(note.contains("low-confidence match (conf=0.52)"), "{note}");
        assert!(note.contains("quality"), "{note}");
        let b1 = body(1);
        assert_eq!(resps[1]["result"]["isError"], false, "{b1}");
        assert!(
            b1.get("confidence_note").is_none(),
            "confident hit stays silent: {b1}"
        );
    }

    #[test]
    fn tap_text_zero_hit_hint_ocr_only() {
        // W5 ③: zero-hit on the OCR face appends the actionable hint
        // and dresses candidates with conf; the non-OCR face keeps
        // the legacy bare list (spec scoping — conf/hint 是 OCR 降级
        // 语义,不扩到纯树面).
        if !shadow_ocr_sidecar() {
            eprintln!("python3 missing — skipping shadow-sidecar test");
            return;
        }
        let resps = serve_once(
            &[
                json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                       "params":{"name":"tap_text","arguments":{
                           "text":"NOPE-MISSING","ocr":true}}})
                .to_string(),
                json!({"jsonrpc":"2.0","id":2,"method":"tools/call",
                       "params":{"name":"tap_text","arguments":{
                           "text":"NOPE-MISSING"}}})
                .to_string(),
            ]
            .join("\n"),
        );
        let t0 = resps[0]["result"]["content"][0]["text"].as_str().unwrap();
        assert_eq!(resps[0]["result"]["isError"], true, "{t0}");
        assert!(t0.contains("hint: no exact match"), "hint missing: {t0}");
        assert!(
            t0.contains("(conf=0.52)"),
            "candidates must dress conf: {t0}"
        );
        assert!(t0.contains("exact:false"), "{t0}");
        let t1 = resps[1]["result"]["content"][0]["text"].as_str().unwrap();
        assert_eq!(resps[1]["result"]["isError"], true, "{t1}");
        assert!(t1.contains("no element with text"), "{t1}");
        assert!(!t1.contains("hint:"), "non-OCR face unchanged: {t1}");
    }

    #[test]
    fn describe_screen_ocr_quality_note_ratio() {
        // W5 ③: fast mode → 1 of 2 OCR elements below the watermark
        // (50% > 30%) → top-level ocr_quality_note; quality mode →
        // the single high-conf element → silent.
        if !shadow_ocr_sidecar() {
            eprintln!("python3 missing — skipping shadow-sidecar test");
            return;
        }
        let resps = serve_once(
            &[
                json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                       "params":{"name":"describe_screen","arguments":{"ocr":true}}})
                .to_string(),
                json!({"jsonrpc":"2.0","id":2,"method":"tools/call",
                       "params":{"name":"describe_screen","arguments":{
                           "ocr":true,"ocr_mode":"quality"}}})
                .to_string(),
            ]
            .join("\n"),
        );
        let body = |i: usize| -> Value {
            serde_json::from_str(resps[i]["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap()
        };
        let b0 = body(0);
        let note = b0["ocr_quality_note"]
            .as_str()
            .expect("50% low-conf must raise the note");
        assert!(note.contains("1/2 OCR elements below conf"), "{note}");
        assert!(note.contains("quality"), "{note}");
        let b1 = body(1);
        assert!(
            b1.get("ocr_quality_note").is_none(),
            "high-conf only stays silent: {b1}"
        );
    }

    #[test]
    fn near_miss_similarity_best_not_document_order() {
        // nit 收编钉:文档序首个子串兄弟 vs 相似度最优——
        // ledger 实证案例形态:候选「WLAN」文档序在前但「更多 WLAN 设置」
        // 编辑距离更近,应选后者。
        let texts = vec!["WLAN".to_string(), "更多 WLAN 设置".to_string()];
        let mut c = json!({"kind":"text"});
        augment_text_diff(&mut c, json!("WLAN 设置"), Some("WLAN 设置"), &texts);
        assert_eq!(
            c["near_miss"], "更多 WLAN 设置",
            "similarity-best must beat document-order-first: {c}"
        );
        // tie 保持文档序稳定
        let texts2 = vec!["ab".to_string(), "ba".to_string()];
        let mut c2 = json!({"kind":"text"});
        augment_text_diff(&mut c2, json!("abc"), Some("abc"), &texts2);
        // 「ab」是 abc 子串兄弟(d=1);「ba」非互含不入选——构造真 tie:
        let texts3 = vec!["abcX".to_string(), "Xabc".to_string()];
        let mut c3 = json!({"kind":"text"});
        augment_text_diff(&mut c3, json!("abc"), Some("abc"), &texts3);
        assert_eq!(c3["near_miss"], "abcX", "tie keeps document order: {c3}");
        let _ = c2;
    }

    #[test]
    fn t4_review_near_miss_adversarial() {
        // t4 复核对抗用例①:多超集同方向时纯编辑距离必须判别——
        // t2 原钉两候选 dist 皆 3(tie),覆盖的是方向优先级而非距离序,
        // 本用例才是「相似度序」核心主张的真考验:文档序在前的是远候选
        let texts = vec!["更多WLAN设置".to_string(), "WLAN设置".to_string()];
        let mut c = json!({"kind":"text"});
        augment_text_diff(&mut c, json!("WLAN"), Some("WLAN"), &texts);
        assert_eq!(
            c["near_miss"], "WLAN设置",
            "same-direction distance must discriminate (dist2 beats dist6 despite doc-order): {c}"
        );
        // 对抗用例②:方向优先压距离——碎片候选(dist 更近)vs 超集候选,
        // 按文档设计超集胜;记录行为与文档一致性
        let texts2 = vec!["蓝牙".to_string(), "蓝牙设置与设备连接管理".to_string()];
        let mut c2 = json!({"kind":"text"});
        augment_text_diff(&mut c2, json!("蓝牙设置"), Some("蓝牙设置"), &texts2);
        assert_eq!(
            c2["near_miss"], "蓝牙设置与设备连接管理",
            "direction priority documented behavior: {c2}"
        );
        // 对抗用例③:MIUI 变体缺口——「显示和亮度」vs「显示与亮度」
        // 无互含关系,编辑距离仅 1 却不入选(过滤仅限子串兄弟)——
        // 钉死现状使缺口显式化,若未来扩展距离候选此断言需更新
        let texts3 = vec!["显示与亮度".to_string()];
        let mut c3 = json!({"kind":"text"});
        augment_text_diff(&mut c3, json!("显示和亮度"), Some("显示和亮度"), &texts3);
        assert_eq!(
            c3["near_miss"], "显示与亮度",
            "tier-2 fallback must surface mutation variant (§105 gap closed): {c3}"
        );
        // 对抗用例④:层级优先——互含兄弟在场时近距变体不得越位
        let texts4 = vec!["显示与亮度".to_string(), "显示和亮度调节".to_string()];
        let mut c4 = json!({"kind":"text"});
        augment_text_diff(&mut c4, json!("显示和亮度"), Some("显示和亮度"), &texts4);
        assert_eq!(
            c4["near_miss"], "显示和亮度调节",
            "containment sibling (tier-1) must outrank near-distance variant: {c4}"
        );
        // 对抗用例⑤:噪声闸——短串大比率差异不得入选(「设置」vs「音量」dist2/len2 ratio1.0)
        let texts5 = vec!["音量".to_string()];
        let mut c5 = json!({"kind":"text"});
        augment_text_diff(&mut c5, json!("设置"), Some("设置"), &texts5);
        assert!(
            c5.get("near_miss").is_none(),
            "short-string high-ratio noise must not hint: {c5}"
        );
        // 对抗用例⑥:dist3 超阈不入(「蓝牙设置」vs「蓝牙连接」dist2 ratio 0.5>0.4 亦不入)
        let texts6 = vec!["蓝牙连接".to_string()];
        let mut c6 = json!({"kind":"text"});
        augment_text_diff(&mut c6, json!("蓝牙设置"), Some("蓝牙设置"), &texts6);
        assert!(
            c6.get("near_miss").is_none(),
            "ratio>0.4 must not hint even at dist2: {c6}"
        );
    }

    #[test]
    fn t4b_review_near_miss_adversarial() {
        // t4 独立复核第二轮对抗(复核者自构,非作者用例):
        // ①碎片方向毒化——泛化短碎片(「设置」处处可见)tier1 压制
        //   高价值 tier2 变体(「WLAN 设定」dist1):碎片方向 dist 远、
        //   信息量少,却是 tier1 必然胜出——钉死现状行为供裁决
        let texts = vec!["设置".to_string(), "WLAN 设定".to_string()];
        let mut c = json!({"kind":"text"});
        augment_text_diff(&mut c, json!("WLAN 设置"), Some("WLAN 设置"), &texts);
        assert_eq!(
            c["near_miss"], "设置",
            "DOCUMENTED-WEAKNESS: generic fragment tier1 suppresses superior tier2 variant: {c}"
        );
        // ②ratio 边界精确通过:d2 len5 → 2*5<=5*2 恰等通过
        let texts2 = vec!["abdce".to_string()];
        let mut c2 = json!({"kind":"text"});
        augment_text_diff(&mut c2, json!("abcde"), Some("abcde"), &texts2);
        assert_eq!(
            c2["near_miss"], "abdce",
            "boundary d2len5 ratio0.4 exact passes: {c2}"
        );
        // ③边界外:d2 len4 → 10>8 排除
        let texts3 = vec!["abxy".to_string()];
        let mut c3 = json!({"kind":"text"});
        augment_text_diff(&mut c3, json!("abcd"), Some("abcd"), &texts3);
        assert!(
            c3.get("near_miss").is_none(),
            "d2len4 ratio0.5 excluded: {c3}"
        );
        // ④d1len3 通过(ratio0.33)——3 字符单变体是否噪声?钉死行为
        let texts4 = vec!["abd".to_string()];
        let mut c4 = json!({"kind":"text"});
        augment_text_diff(&mut c4, json!("abc"), Some("abc"), &texts4);
        assert_eq!(c4["near_miss"], "abd", "d1len3 passes gate: {c4}");
        // ⑤tier2 同距 tie 文档序稳定
        let texts5 = vec!["显示义亮度".to_string(), "显示与亮度".to_string()];
        let mut c5 = json!({"kind":"text"});
        augment_text_diff(&mut c5, json!("显示和亮度"), Some("显示和亮度"), &texts5);
        assert_eq!(
            c5["near_miss"], "显示义亮度",
            "tier2 tie keeps document order: {c5}"
        );
        // ⑥tier1 互含候选存在时即使 dist 远亦压 tier2 近变体(层级绝对优先)
        let texts6 = vec![
            "更多更多更多WLAN设置扩展".to_string(),
            "WLAN 设置".to_string(),
        ];
        let mut c6 = json!({"kind":"text"});
        augment_text_diff(&mut c6, json!("WLAN设置"), Some("WLAN设置"), &texts6);
        // 「WLAN 设置」含空格非互含(目标无空格)→tier2 dist1;
        // 「更多…扩展」超集 tier1——层级优先胜出
        assert_eq!(
            c6["near_miss"], "更多更多更多WLAN设置扩展",
            "tier1 absolute priority regardless of distance gap: {c6}"
        );
    }

    #[test]
    fn edit_distance_chars_basic() {
        assert_eq!(edit_distance_chars("abc", "abc"), 0);
        assert_eq!(edit_distance_chars("WLAN", "WLAN 设置"), 3);
        assert_eq!(edit_distance_chars("更多 WLAN 设置", "WLAN 设置"), 3);
        assert_eq!(edit_distance_chars("", ""), 0);
        assert_eq!(edit_distance_chars("设", ""), 1);
    }
}
