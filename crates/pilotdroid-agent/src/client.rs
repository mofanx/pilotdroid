//! Framed RPC client over a TCP stream (typically `adb forward`-ed to
//! `localabstract:pilotdroid`).

use std::io::ErrorKind;
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use pilotdroid_proto::payload::*;
use pilotdroid_proto::*;

use crate::{AgentError, Result};

pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5);

// MotionEvent.ACTION_* (android.view.MotionEvent) — stable across API levels.
const ACTION_DOWN: u8 = 0;
const ACTION_UP: u8 = 1;
const ACTION_MOVE: u8 = 2;
/// Gap between DOWN and UP for a synthesized tap.
const TAP_DURATION_MS: u64 = 60;

/// One-shot framed RPC client. Sync I/O — the socket is a localhost forward,
/// so a blocking TcpStream with timeouts is sufficient and keeps the client
/// usable from any thread context.
pub struct AgentClient {
    stream: TcpStream,
    next_req: u32,
}

impl AgentClient {
    /// Connect to `addr` (e.g. `127.0.0.1:17900`) with the default timeout.
    pub fn connect(addr: SocketAddr) -> Result<Self> {
        Self::connect_timeout(addr, DEFAULT_TIMEOUT)
    }

    pub fn connect_timeout(addr: SocketAddr, timeout: Duration) -> Result<Self> {
        let stream = TcpStream::connect_timeout(&addr, timeout)?;
        stream.set_read_timeout(Some(timeout))?;
        stream.set_write_timeout(Some(timeout))?;
        stream.set_nodelay(true)?;
        Ok(Self {
            stream,
            next_req: 0,
        })
    }

    /// HELLO handshake — returns agent version + capability bitmap.
    pub fn hello(&mut self) -> Result<HelloAck> {
        let f = self.request(
            OpCode::Hello,
            encode(&HelloReq {
                proto: PROTOCOL_VERSION,
            })?,
        )?;
        expect(&f, OpCode::HelloAck, "HELLO_ACK")?;
        Ok(decode(&f.payload)?)
    }

    /// PING — heartbeat round trip (response must be PONG).
    pub fn ping(&mut self) -> Result<()> {
        let f = self.request(OpCode::Ping, Vec::new())?;
        expect(&f, OpCode::Pong, "PONG")
    }

    /// INJECT a MotionEvent sequence (kind + points describe the gesture).
    pub fn inject(&mut self, req: InjectReq) -> Result<InjectAck> {
        let f = self.request(OpCode::Inject, encode(&req)?)?;
        expect(&f, OpCode::InjectResult, "INJECT_RESULT")?;
        Ok(decode(&f.payload)?)
    }

    /// INJECT with the NOACK flag — fire-and-forget, no response frame is
    /// sent by the agent (docs/02 §4.5). Execution errors are dropped
    /// device-side; use only for discardable ops.
    pub fn inject_noack(&mut self, req: InjectReq) -> Result<()> {
        self.request_noack(OpCode::Inject, encode(&req)?)
    }

    /// Convenience: simple tap at (x, y) — ACTION_DOWN + ACTION_UP.
    pub fn tap(&mut self, x: f32, y: f32, wait_finish: bool) -> Result<InjectAck> {
        self.inject(InjectReq {
            kind: InjectKind::Tap,
            points: vec![
                MotionPoint {
                    action: ACTION_DOWN,
                    x,
                    y,
                    t_ms: 0,
                    pid: None,
                },
                MotionPoint {
                    action: ACTION_UP,
                    x,
                    y,
                    t_ms: TAP_DURATION_MS,
                    pid: None,
                },
            ],
            wait_finish,
            keycode: None,
            meta: None,
            backend: None,
        })
    }

    /// Convenience: [`tap`](Self::tap) + NOACK — returns after the write.
    pub fn tap_noack(&mut self, x: f32, y: f32) -> Result<()> {
        self.inject_noack(InjectReq {
            kind: InjectKind::Tap,
            points: vec![
                MotionPoint {
                    action: ACTION_DOWN,
                    x,
                    y,
                    t_ms: 0,
                    pid: None,
                },
                MotionPoint {
                    action: ACTION_UP,
                    x,
                    y,
                    t_ms: TAP_DURATION_MS,
                    pid: None,
                },
            ],
            wait_finish: false,
            keycode: None,
            meta: None,
            backend: None,
        })
    }

    /// Convenience: KEY — KeyEvent down+up through the same
    /// `injectInputEvent` channel (docs/02 §4.7). `keycode` is an
    /// `android.view.KeyEvent.KEYCODE_*` value (back=4, home=3,
    /// recent=187); `meta` is the metaState, `None` = 0.
    pub fn press(&mut self, keycode: u32, meta: Option<u32>) -> Result<InjectAck> {
        self.inject(InjectReq {
            kind: InjectKind::Key,
            points: vec![],
            wait_finish: false,
            keycode: Some(keycode),
            meta,
            backend: None,
        })
    }

    /// Convenience: swipe — interpolates a straight DOWN→MOVE…→UP event
    /// sequence (docs/02 §4.7). `steps` MOVE points are placed ~10ms apart;
    /// `duration_ms` is the total gesture time.
    pub fn swipe(
        &mut self,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        duration_ms: u64,
    ) -> Result<InjectAck> {
        let steps = ((duration_ms / 10) as usize).clamp(1, 60);
        let mut points = Vec::with_capacity(steps + 2);
        points.push(MotionPoint {
            action: ACTION_DOWN,
            x: x1,
            y: y1,
            t_ms: 0,
            pid: None,
        });
        for i in 1..=steps {
            let t = i as f32 / (steps + 1) as f32;
            points.push(MotionPoint {
                action: ACTION_MOVE,
                x: x1 + (x2 - x1) * t,
                y: y1 + (y2 - y1) * t,
                t_ms: (duration_ms as f32 * t) as u64,
                pid: None,
            });
        }
        points.push(MotionPoint {
            action: ACTION_UP,
            x: x2,
            y: y2,
            t_ms: duration_ms,
            pid: None,
        });
        self.inject(InjectReq {
            kind: InjectKind::Swipe,
            points,
            wait_finish: true,
            keycode: None,
            meta: None,
            backend: None,
        })
    }

    /// long-press-drag: press and hold at (x1,y1) for `hold_ms` (tripping
    /// the receiver's long-press detection), then drag to (x2,y2) over
    /// `drag_ms` — ONE continuous gesture (DOWN..MOVE..UP), not a
    /// long-click followed by a separate swipe. Pure host-side
    /// composition: the wire already carries arbitrary point sequences
    /// with per-point t_ms, and the agent schedules them wall-clock.
    pub fn long_press_drag(
        &mut self,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        hold_ms: u64,
        drag_ms: u64,
    ) -> Result<InjectAck> {
        let points = long_press_drag_motion((x1, y1), (x2, y2), hold_ms, drag_ms);
        self.inject(InjectReq {
            kind: InjectKind::Swipe,
            points,
            wait_finish: true,
            keycode: None,
            meta: None,
            backend: None,
        })
    }

    /// Convenience: u2 `swipe_points` parity — polyline swipe through
    /// waypoints. MOVE events are arc-length parameterized (constant
    /// velocity along the path) ~10ms apart, same spacing heuristic as
    /// `swipe`. Errors instead of sending a degenerate gesture: fewer
    /// than 2 waypoints, or a zero-length path. The wire already
    /// carries arbitrary point sequences — this is pure host-side
    /// interpolation, no agent change.
    pub fn swipe_points(&mut self, pts: &[(f32, f32)], duration_ms: u64) -> Result<InjectAck> {
        let points = polyline_motion(pts, duration_ms)?;
        self.inject(InjectReq {
            kind: InjectKind::Swipe,
            points,
            wait_finish: true,
            keycode: None,
            meta: None,
            backend: None,
        })
    }

    /// DUMP — returns the UI hierarchy XML.
    pub fn dump(&mut self) -> Result<String> {
        let f = self.request(
            OpCode::Dump,
            encode(&DumpReq {
                format: "xml".into(),
            })?,
        )?;
        expect(&f, OpCode::Dump, "DUMP response")?;
        let ack: DumpAck = decode(&f.payload)?;
        Ok(ack.xml)
    }

    /// QUERY — selector lookup on the resident tree (docs/02 §4.4).
    pub fn query(&mut self, req: QueryReq) -> Result<QueryAck> {
        let f = self.request(OpCode::Query, encode(&req)?)?;
        expect(&f, OpCode::Query, "QUERY response")?;
        Ok(decode(&f.payload)?)
    }

    /// Convenience: `query` reduced to the exists bit.
    pub fn exists(&mut self, selector: Selector) -> Result<bool> {
        Ok(self
            .query(QueryReq {
                selector,
                attrs: None,
            })?
            .found)
    }

    /// TEXT — `ACTION_SET_TEXT` on the focused node (docs/02 §4.4).
    pub fn set_text(&mut self, text: &str, clear: bool) -> Result<()> {
        let f = self.request(
            OpCode::Text,
            encode(&TextReq {
                text: text.into(),
                clear: Some(clear),
            })?,
        )?;
        expect(&f, OpCode::Text, "TEXT response")?;
        let ack: TextAck = decode(&f.payload)?;
        if !ack.ok {
            return Err(AgentError::Remote {
                code: "TEXT_FAILED".into(),
                message: "ACTION_SET_TEXT returned false".into(),
            });
        }
        Ok(())
    }

    /// BATCH — ordered op array, one response frame with per-op results
    /// (docs/02 §4.1/4.2).
    pub fn batch(&mut self, req: BatchReq) -> Result<BatchAck> {
        let f = self.request(OpCode::Batch, encode(&req)?)?;
        expect(&f, OpCode::BatchResult, "BATCH_RESULT")?;
        Ok(decode(&f.payload)?)
    }

    /// Convenience: BATCH with default policy (fail-stop, no deadline).
    pub fn batch_ops(&mut self, ops: Vec<BatchOp>) -> Result<BatchAck> {
        self.batch(BatchReq {
            ops,
            fail_policy: FailPolicy::Stop,
            deadline_ms: None,
            poll_ms: None,
        })
    }

    /// SCREENSHOT — returns (format, image bytes). `scale` ∈ (0,1]
    /// downscales on-device before encoding (docs/02 §4.4); `None` keeps the
    /// M1 two-field wire shape.
    pub fn screenshot(
        &mut self,
        format: &str,
        quality: u8,
        scale: Option<f32>,
    ) -> Result<(String, Vec<u8>)> {
        let f = self.request(
            OpCode::Screenshot,
            encode(&ShotReq {
                format: format.into(),
                quality,
                scale,
            })?,
        )?;
        expect(&f, OpCode::Screenshot, "SCREENSHOT response")?;
        let ack: ShotAck = decode(&f.payload)?;
        Ok((ack.format, ack.data.into_vec()))
    }

    /// STREAM_CTRL start (docs/02 §4.8) — the returned `socket` names the
    /// localabstract the media channel listens on; the caller forwards a
    /// second port to it and connects a [`MediaClient`](crate::MediaClient).
    /// `ERR_STREAM_BUSY` (Remote) when a stream is already bound to a
    /// control session.
    pub fn stream_start(&mut self, req: StreamCtrlReq) -> Result<StreamStartAck> {
        let f = self.request(OpCode::StreamCtrl, encode(&req)?)?;
        expect(&f, OpCode::StreamCtrl, "STREAM_CTRL response")?;
        Ok(decode(&f.payload)?)
    }

    /// STREAM_CTRL stop — agent joins the capture thread and reports
    /// `{frames_sent, dropped}` (§4.8 cleanup semantics).
    pub fn stream_stop(&mut self) -> Result<StreamStopAck> {
        let f = self.request(
            OpCode::StreamCtrl,
            encode(&StreamCtrlReq {
                op: StreamOp::Stop,
                fps: None,
                scale: None,
                quality: None,
                format: None,
            })?,
        )?;
        expect(&f, OpCode::StreamCtrl, "STREAM_CTRL response")?;
        Ok(decode(&f.payload)?)
    }

    /// WATCH — device-side "when selector appears, act" loop (CAP_WATCH,
    /// docs/02 §4.9). Detection latency is one tree-walk, not a host
    /// round-trip per poll.
    pub fn watch(&mut self, req: WatchReq) -> Result<WatchAck> {
        let f = self.request(OpCode::Watch, encode(&req)?)?;
        expect(&f, OpCode::Watch, "WATCH response")?;
        Ok(decode(&f.payload)?)
    }

    /// `WATCH_ARM` (§4.9 async): ack returns immediately; hits arrive as
    /// ui_event frames on the media socket ([`MediaClient::recv_event`]).
    pub fn watch_arm(&mut self, req: WatchArmReq) -> Result<WatchArmAck> {
        let f = self.request(OpCode::WatchArm, encode(&req)?)?;
        expect(&f, OpCode::WatchArm, "WATCH_ARM response")?;
        Ok(decode(&f.payload)?)
    }

    pub fn watch_disarm(&mut self, watch_id: u32) -> Result<WatchDisarmAck> {
        let f = self.request(OpCode::WatchDisarm, encode(&WatchDisarmReq { watch_id })?)?;
        expect(&f, OpCode::WatchDisarm, "WATCH_DISARM response")?;
        Ok(decode(&f.payload)?)
    }

    /// `APP_INFO` (CAP_APP_INFO): foreground pkg via UiAutomation — ~ms,
    /// no `dumpsys` spawn. `activity` is always None by design.
    pub fn app_info(&mut self) -> Result<AppInfoAck> {
        let f = self.request(OpCode::AppInfo, encode(&AppInfoReq {})?)?;
        expect(&f, OpCode::AppInfo, "APP_INFO response")?;
        Ok(decode(&f.payload)?)
    }

    /// USAGE_STATS (CAP_USAGE): per-day usage aggregation. Agent-side
    /// rejects begin>=end with ERR_ARGS.
    pub fn usage_stats(
        &mut self,
        begin_ms: i64,
        end_ms: i64,
        packages: Option<Vec<String>>,
    ) -> Result<UsageStatsAck> {
        let f = self.request(
            OpCode::UsageStats,
            encode(&UsageStatsReq {
                begin_ms,
                end_ms,
                packages,
            })?,
        )?;
        expect(&f, OpCode::UsageStats, "USAGE_STATS response")?;
        Ok(decode(&f.payload)?)
    }

    /// USAGE_ACCESS probe: is UsageStatsManager reachable as shell.
    pub fn usage_access(&mut self) -> Result<UsageAccessAck> {
        let f = self.request(OpCode::UsageAccess, encode(&UsageAccessReq {})?)?;
        expect(&f, OpCode::UsageAccess, "USAGE_ACCESS response")?;
        Ok(decode(&f.payload)?)
    }

    /// Ask the agent to exit (AGENT_STOP). The agent may close the socket
    /// before/instead of replying, so a missing response is success too.
    pub fn stop(&mut self) -> Result<()> {
        let req_id = self.alloc_req();
        Frame::new(
            Channel::Control,
            OpCode::AgentStop as u16,
            0,
            req_id,
            Vec::new(),
        )
        .write_to(&mut self.stream)?;
        match self.read_response() {
            Ok(resp) if resp.header.flags & flags::ERROR != 0 => {
                let ack: ErrorAck = decode(&resp.payload)?;
                Err(AgentError::Remote {
                    code: ack.code,
                    message: ack.message,
                })
            }
            _ => Ok(()),
        }
    }

    /// Low-level escape hatch: send `op` + raw msgpack `payload`, apply the
    /// common req_id/timeout/ERROR-flag handling, return the response frame.
    /// Useful for opcodes without a typed wrapper yet (e.g. Query, Batch).
    pub fn call(&mut self, op: OpCode, payload: Vec<u8>) -> Result<Frame> {
        self.request(op, payload)
    }

    fn alloc_req(&mut self) -> u32 {
        let id = self.next_req;
        self.next_req = self.next_req.wrapping_add(1);
        id
    }

    fn request_noack(&mut self, op: OpCode, payload: Vec<u8>) -> Result<()> {
        let req_id = self.alloc_req();
        Frame::new(Channel::Control, op as u16, flags::NOACK, req_id, payload)
            .write_to(&mut self.stream)?;
        Ok(())
    }

    fn request(&mut self, op: OpCode, payload: Vec<u8>) -> Result<Frame> {
        let req_id = self.alloc_req();
        Frame::new(Channel::Control, op as u16, 0, req_id, payload).write_to(&mut self.stream)?;
        let resp = self.read_response()?;
        if resp.header.req_id != req_id {
            return Err(AgentError::ReqIdMismatch {
                sent: req_id,
                got: resp.header.req_id,
            });
        }
        if resp.header.flags & flags::ERROR != 0 {
            let ack: ErrorAck = decode(&resp.payload)?;
            return Err(AgentError::Remote {
                code: ack.code,
                message: ack.message,
            });
        }
        Ok(resp)
    }

    fn read_response(&mut self) -> Result<Frame> {
        Frame::read_from(&mut self.stream).map_err(|e| match e {
            ProtocolError::Io(io) => map_read_error(io),
            other => AgentError::Protocol(other),
        })
    }
}

fn expect(f: &Frame, ty: OpCode, what: &'static str) -> Result<()> {
    if f.header.msg_type != ty as u16 {
        return Err(AgentError::UnexpectedResponse {
            expected: what,
            actual: f.header.msg_type,
        });
    }
    Ok(())
}

/// Map stream read errors to [`AgentError`], treating timeout-ish kinds
/// (`TimedOut`/`WouldBlock` on a socket with read timeout set) as Timeout.
fn map_read_error(e: std::io::Error) -> AgentError {
    match e.kind() {
        ErrorKind::TimedOut | ErrorKind::WouldBlock => AgentError::Timeout,
        _ => AgentError::Io(e),
    }
}

/// Arc-length-parameterized polyline interpolation — the pure heart of
/// `long_press_drag` point composition, extracted for unit tests.
/// DOWN at t=0, stationary dwell MOVEs across the hold window, then
/// interpolated drag MOVEs, UP at hold+drag. One continuous gesture.
fn long_press_drag_motion(
    from: (f32, f32),
    to: (f32, f32),
    hold_ms: u64,
    drag_ms: u64,
) -> Vec<MotionPoint> {
    let (x1, y1) = from;
    let (x2, y2) = to;
    let mut points = Vec::new();
    points.push(MotionPoint {
        action: ACTION_DOWN,
        x: x1,
        y: y1,
        t_ms: 0,
        pid: None,
    });
    // Dwell: stationary MOVEs across the hold window — closer to a real
    // finger and harmless to long-press slop detection (coords fixed).
    for i in 1..=2 {
        points.push(MotionPoint {
            action: ACTION_MOVE,
            x: x1,
            y: y1,
            t_ms: hold_ms * i / 3,
            pid: None,
        });
    }
    let steps = ((drag_ms / 10) as usize).clamp(1, 60);
    for i in 1..=steps {
        let t = i as f32 / (steps + 1) as f32;
        points.push(MotionPoint {
            action: ACTION_MOVE,
            x: x1 + (x2 - x1) * t,
            y: y1 + (y2 - y1) * t,
            t_ms: hold_ms + (drag_ms as f32 * t) as u64,
            pid: None,
        });
    }
    points.push(MotionPoint {
        action: ACTION_UP,
        x: x2,
        y: y2,
        t_ms: hold_ms + drag_ms,
        pid: None,
    });
    points
}

/// `swipe_points`, extracted for unit tests. Constant velocity along
/// the path: MOVE events ~10ms apart land at arc-length-proportional
/// positions, so long segments don't starve short ones. Errors on
/// fewer than 2 waypoints or a zero-length path (degenerate gestures
/// rejected host-side, never injected).
fn polyline_motion(pts: &[(f32, f32)], duration_ms: u64) -> Result<Vec<MotionPoint>> {
    if pts.len() < 2 {
        return Err(crate::AgentError::Args(
            "swipe_points needs >= 2 waypoints".into(),
        ));
    }
    // Cumulative arc length at each waypoint.
    let mut cum = Vec::with_capacity(pts.len());
    cum.push(0.0f32);
    for w in pts.windows(2) {
        let dx = w[1].0 - w[0].0;
        let dy = w[1].1 - w[0].1;
        cum.push(cum.last().unwrap() + (dx * dx + dy * dy).sqrt());
    }
    let total = *cum.last().unwrap();
    if total <= 0.0 {
        return Err(crate::AgentError::Args(
            "swipe_points path has zero length".into(),
        ));
    }
    // Position at arc length `s` — piecewise-linear along the polyline.
    let at = |s: f32| -> (f32, f32) {
        let i = match cum.iter().position(|&c| c >= s) {
            Some(0) | None => return *pts.last().unwrap(),
            Some(i) => i,
        };
        let (s0, s1) = (cum[i - 1], cum[i]);
        let f = if s1 > s0 { (s - s0) / (s1 - s0) } else { 0.0 };
        (
            pts[i - 1].0 + (pts[i].0 - pts[i - 1].0) * f,
            pts[i - 1].1 + (pts[i].1 - pts[i - 1].1) * f,
        )
    };
    let steps = ((duration_ms / 10) as usize).clamp(1, 60);
    let mut points = Vec::with_capacity(steps + 2);
    points.push(MotionPoint {
        action: ACTION_DOWN,
        x: pts[0].0,
        y: pts[0].1,
        t_ms: 0,
        pid: None,
    });
    for i in 1..=steps {
        let t = i as f32 / (steps + 1) as f32;
        let (x, y) = at(total * t);
        points.push(MotionPoint {
            action: ACTION_MOVE,
            x,
            y,
            t_ms: (duration_ms as f32 * t) as u64,
            pid: None,
        });
    }
    let last = *pts.last().unwrap();
    points.push(MotionPoint {
        action: ACTION_UP,
        x: last.0,
        y: last.1,
        t_ms: duration_ms,
        pid: None,
    });
    Ok(points)
}

#[cfg(test)]
mod polyline_tests {
    use super::*;

    #[test]
    fn v_shape_passes_through_middle_waypoint() {
        // V-shape (100,1000)→(100,500)→(100,1000): the midpoint in TIME
        // must sit near the apex (100,500) — endpoint-only interpolation
        // would collapse this to a zero-net line and never visit y≈500.
        let pts =
            polyline_motion(&[(100.0, 1000.0), (100.0, 500.0), (100.0, 1000.0)], 600).unwrap();
        assert_eq!(pts.first().unwrap().action, ACTION_DOWN);
        assert_eq!(pts.last().unwrap().action, ACTION_UP);
        let mid_t = 300u64;
        let mid = pts.iter().min_by_key(|p| p.t_ms.abs_diff(mid_t)).unwrap();
        assert!(
            (mid.y - 500.0).abs() < 60.0,
            "time-midpoint must pass through the V apex, got y={}",
            mid.y
        );
    }

    #[test]
    fn constant_velocity_proportional_segments() {
        // L-shape with a long leg (900px) and a short leg (100px):
        // constant velocity means the corner (arc fraction 0.9) is
        // crossed at ~90% of the duration, not at the waypoint-count
        // fraction (0.5).
        let pts = polyline_motion(&[(0.0, 0.0), (900.0, 0.0), (900.0, 100.0)], 1000).unwrap();
        let corner_cross = pts
            .iter()
            .filter(|p| p.action == ACTION_MOVE)
            .find(|p| p.y > 0.0)
            .expect("some MOVE must enter the vertical leg");
        assert!(
            corner_cross.t_ms > 800,
            "vertical leg must start after ~90% of duration, got t={}",
            corner_cross.t_ms
        );
    }

    #[test]
    fn rejects_degenerate_input() {
        assert!(polyline_motion(&[(1.0, 1.0)], 300).is_err(), "single point");
        assert!(polyline_motion(&[], 300).is_err(), "empty");
        assert!(
            polyline_motion(&[(5.0, 5.0), (5.0, 5.0)], 300).is_err(),
            "zero-length path"
        );
    }

    #[test]
    fn long_press_drag_timeline() {
        let pts = long_press_drag_motion((100.0, 200.0), (300.0, 200.0), 600, 400);
        assert_eq!((pts[0].action, pts[0].t_ms), (ACTION_DOWN, 0));
        let up = pts.last().unwrap();
        assert_eq!(
            (up.action, up.x, up.y, up.t_ms),
            (ACTION_UP, 300.0, 200.0, 1000)
        );
        // dwell 窗内所有 MOVE 必须停在原点(长按 slop 不破位)
        for p in pts
            .iter()
            .filter(|p| p.t_ms <= 600 && p.action == ACTION_MOVE)
        {
            assert_eq!((p.x, p.y), (100.0, 200.0), "dwell MOVE must stay at origin");
        }
        // 拖拽段单调推进且严格在 hold 之后
        let drag_moves: Vec<_> = pts
            .iter()
            .filter(|p| p.t_ms > 600 && p.action == ACTION_MOVE)
            .collect();
        assert!(!drag_moves.is_empty());
        for w in drag_moves.windows(2) {
            assert!(w[1].x >= w[0].x && w[1].t_ms > w[0].t_ms, "drag monotonic");
        }
        // 时序整体单调非降
        for w in pts.windows(2) {
            assert!(w[1].t_ms >= w[0].t_ms);
        }
    }

    #[test]
    fn endpoints_exact_and_timing_monotonic() {
        let pts = polyline_motion(&[(10.0, 20.0), (30.0, 40.0), (50.0, 20.0)], 300).unwrap();
        assert_eq!((pts[0].x, pts[0].y, pts[0].t_ms), (10.0, 20.0, 0));
        let up = pts.last().unwrap();
        assert_eq!((up.x, up.y, up.t_ms), (50.0, 20.0, 300));
        assert!(
            pts.windows(2).all(|w| w[0].t_ms < w[1].t_ms),
            "monotonic t_ms"
        );
    }
}
