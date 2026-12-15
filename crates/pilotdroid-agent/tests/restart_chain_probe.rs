//! Empirical restart-chain probe — NOT a CI test, not run by default.
//!
//! Measures facade/transport behavior across three disaster layers on a real
//! device (t2 lane, spike/doctor/restart-chain-autopsy.md):
//!   PD_PROBE_SCENARIO=killserver   host adb server death (private -P server)
//!   PD_PROBE_SCENARIO=adbdrestart  device-side adbd restart (adb root toggle)
//!   PD_PROBE_SCENARIO=reboot       full device reboot
//!
//! Gated: skips unless PD_PROBE_SERIAL + PD_PROBE_SCENARIO are set.
//! PD_ADB_PORT selects the adb server (default 5999 — the isolated plane).
//! Output lines are `PROBE|scenario|phase|k=v;...` for greppable evidence.

use std::process::Command;
use std::time::{Duration, Instant};

use pilotdroid_adb::{AdbClient, AdbTransport};
use pilotdroid_agent::Device;
use pilotdroid_proto::payload::Selector;

fn env(k: &str) -> Option<String> {
    std::env::var(k).ok().filter(|v| !v.is_empty())
}

/// Host-side adb CLI invocation against the chosen server port — disaster
/// triggers and snapshot reads deliberately bypass pilotdroid's own transport
/// so the measurement plane is independent of the measured plane.
fn adb_cli(port: u16, args: &[&str]) -> (bool, String) {
    let port_s = port.to_string();
    let mut full = vec!["-P", port_s.as_str()];
    full.extend_from_slice(args);
    let out = Command::new("adb").args(&full).output().expect("spawn adb");
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    if !err.trim().is_empty() {
        text.push_str(&format!("|stderr:{}", err.trim()));
    }
    (out.status.success(), text.trim().replace('\n', "\\n"))
}

fn line(scn: &str, phase: &str, kv: &str) {
    println!("PROBE|{scn}|{phase}|{kv}");
}

fn agent_pid(adb: &mut AdbClient, serial: &str) -> String {
    match adb.shell(serial, "ps -A -o PID,ARGS") {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            for l in stdout.lines() {
                if l.contains("pilotdroid.Agent") {
                    return l.split_whitespace().next().unwrap_or("?").to_string();
                }
            }
            "none".to_string()
        }
        Err(e) => format!("shellerr:{e}"),
    }
}

fn sel() -> Selector {
    Selector {
        pkg: Some("com.android.settings".to_string()),
        ..Default::default()
    }
}

fn op_probe<S: pilotdroid_adb::AdbTransport>(session: &mut pilotdroid_agent::Session<S>) -> String {
    let t0 = Instant::now();
    match session.exists(sel()) {
        Ok(found) => format!("op=ok;found={found};ms={}", t0.elapsed().as_millis()),
        Err(e) => format!(
            "op=err;kind={};ms={}",
            err_kind(&e),
            t0.elapsed().as_millis()
        ),
    }
}

fn err_kind(e: &pilotdroid_agent::AgentError) -> String {
    use pilotdroid_agent::AgentError::*;
    match e {
        Io(io) => format!("Io({})", io.kind()),
        Timeout => "Timeout".to_string(),
        Protocol(_) => "Protocol".to_string(),
        Adb(a) => format!("Adb({a})").replace([' ', '\n'], "_"),
        Remote { code, .. } => format!("Remote({code})"),
        Recover { stage, detail } => format!(
            "Recover(stage={stage};{})",
            detail
                .chars()
                .take(120)
                .collect::<String>()
                .replace([' ', '\n'], "_")
        ),
        other => format!("{other}").replace([' ', '\n'], "_"),
    }
}

#[test]
fn restart_chain_probe() {
    let Some(serial) = env("PD_PROBE_SERIAL") else {
        eprintln!("SKIP: PD_PROBE_SERIAL unset");
        return;
    };
    let Some(scn) = env("PD_PROBE_SCENARIO") else {
        eprintln!("SKIP: PD_PROBE_SCENARIO unset");
        return;
    };
    let port: u16 = env("PD_ADB_PORT")
        .and_then(|v| v.parse().ok())
        .unwrap_or(5999);

    // -- P0 baseline: fresh session over the isolated server ----------------
    let t0 = Instant::now();
    let adb = match AdbClient::at(port) {
        Ok(a) => a,
        Err(e) => {
            line(&scn, "baseline", &format!("fatal=adb_client_at:{e}"));
            return;
        }
    };
    let mut snap = match AdbClient::at(port) {
        Ok(a) => a,
        Err(e) => {
            line(&scn, "baseline", &format!("fatal=adb_client_at2:{e}"));
            return;
        }
    };
    let mut session = match Device::with_transport(adb, serial.clone()).session() {
        Ok(s) => s,
        Err(e) => {
            line(
                &scn,
                "baseline",
                &format!("fatal=session_establish:{}", err_kind(&e)),
            );
            return;
        }
    };
    line(
        &scn,
        "baseline",
        &format!("session_establish_ms={}", t0.elapsed().as_millis()),
    );
    line(&scn, "baseline", &op_probe(&mut session));
    let pid0 = agent_pid(&mut snap, &serial);
    let (_, fw0) = adb_cli(port, &["forward", "--list"]);
    line(
        &scn,
        "snapshot",
        &format!("agent_pid={pid0};forwards={fw0}"),
    );

    // -- P1 disaster --------------------------------------------------------
    match scn.as_str() {
        "killserver" => {
            let (ok, out) = adb_cli(port, &["kill-server"]);
            line(
                &scn,
                "disaster",
                &format!("act=kill-server;ok={ok};out={out}"),
            );
            std::thread::sleep(Duration::from_millis(800));
            // First op against the dead server: what does the caller see?
            line(&scn, "post_op_deadserver", &op_probe(&mut session));
            // Operator restarts the server (adb CLI auto-start analogue).
            let (ok, out) = adb_cli(port, &["start-server"]);
            line(
                &scn,
                "operator",
                &format!("act=start-server;ok={ok};out={out}"),
            );
            std::thread::sleep(Duration::from_millis(1500));
        }
        "adbdrestart" => {
            let (ok, out) = adb_cli(port, &["-s", &serial, "root"]);
            line(&scn, "disaster", &format!("act=adb_root;ok={ok};out={out}"));
            std::thread::sleep(Duration::from_millis(500));
            let (ok, out) = adb_cli(port, &["-s", &serial, "wait-for-device"]);
            line(
                &scn,
                "disaster",
                &format!("act=wait-for-device;ok={ok};out={out}"),
            );
            std::thread::sleep(Duration::from_millis(3000));
        }
        "reboot" => {
            let (ok, out) = adb_cli(port, &["-s", &serial, "shell", "reboot"]);
            line(
                &scn,
                "disaster",
                &format!("act=shell_reboot;ok={ok};out={out}"),
            );
            let boot0 = Instant::now();
            let mut booted = false;
            for _ in 0..80 {
                std::thread::sleep(Duration::from_secs(2));
                let (ok, out) = adb_cli(
                    port,
                    &["-s", &serial, "shell", "getprop", "sys.boot_completed"],
                );
                if ok && out.trim().starts_with('1') {
                    booted = true;
                    break;
                }
            }
            line(
                &scn,
                "disaster",
                &format!(
                    "boot_completed={booted};reboot_walltime_s={}",
                    boot0.elapsed().as_secs()
                ),
            );
            std::thread::sleep(Duration::from_millis(2000));
        }
        "tcpdrop" => {
            // TCP transport loss without any device-side death: isolates the
            // transport variable from the process-death variable.
            let (ok, out) = adb_cli(port, &["disconnect", &serial]);
            line(
                &scn,
                "disaster",
                &format!("act=disconnect;ok={ok};out={out}"),
            );
            std::thread::sleep(Duration::from_millis(800));
            line(&scn, "post_op_disconnected", &op_probe(&mut session));
            let (ok, out) = adb_cli(port, &["connect", &serial]);
            line(&scn, "operator", &format!("act=connect;ok={ok};out={out}"));
            std::thread::sleep(Duration::from_millis(2000));
        }
        other => {
            line(&scn, "fatal", &format!("unknown_scenario={other}"));
            return;
        }
    }

    // -- P2 post-disaster probes ---------------------------------------------
    let pid1 = agent_pid(&mut snap, &serial);
    let (_, fw1) = adb_cli(port, &["forward", "--list"]);
    line(
        &scn,
        "post_snapshot",
        &format!("agent_pid_before={pid0};agent_pid_after={pid1};forwards_after={fw1}"),
    );

    // Existing session op: dead-transport detection + watchdog ladder.
    line(&scn, "post_op_existing_session", &op_probe(&mut session));
    line(
        &scn,
        "post_session_generation",
        &format!("generation={}", session.generation()),
    );

    // Fresh session establishment cost post-disaster.
    let t1 = Instant::now();
    match AdbClient::at(port) {
        Ok(adb2) => match Device::with_transport(adb2, serial.clone()).session() {
            Ok(mut s2) => {
                let est = t1.elapsed().as_millis();
                let op = op_probe(&mut s2);
                line(
                    &scn,
                    "post_fresh_session",
                    &format!("establish_ms={est};{op}"),
                );
            }
            Err(e) => line(
                &scn,
                "post_fresh_session",
                &format!("establish=err;kind={}", err_kind(&e)),
            ),
        },
        Err(e) => line(&scn, "post_fresh_session", &format!("fatal=adb2:{e}")),
    }

    let pid2 = agent_pid(&mut snap, &serial);
    line(&scn, "final", &format!("agent_pid_final={pid2}"));
}
