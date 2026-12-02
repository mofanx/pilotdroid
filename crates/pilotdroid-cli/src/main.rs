mod agent;
mod serve;
mod setup;
mod som;

#[cfg(test)]
mod agent_smoke;

use std::path::PathBuf;

use anyhow::{bail, Context, Result};
use clap::{Args, Parser, Subcommand, ValueEnum};
use pilotdroid_adb::{AdbClient, AdbTransport};
use pilotdroid_agent::{AgentManager, AGENT_SOCKET};

/// pilotdroid — independent Android automation (docs/ for design).
#[derive(Parser)]
#[command(version, about)]
struct Cli {
    /// Device serial. Optional when exactly one device is connected.
    #[arg(short = 's', long, global = true)]
    device: Option<String>,

    /// adb server port (default 5037).
    #[arg(long, global = true, default_value_t = 5037)]
    adb_port: u16,

    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// List connected devices (adb devices).
    Devices,

    /// Run a command through `adb shell`, print raw output.
    ///
    /// By default each argument is single-quoted before being sent, so
    /// `shell echo "a b"` reaches the device as `echo 'a b'` (exec-style
    /// argv semantics). Use `--raw` to hand the string to remote `sh -c`
    /// verbatim, e.g. `shell --raw 'echo a; echo b >&2'`.
    Shell {
        /// Pass the command line to remote `sh -c` verbatim instead of
        /// quoting each argument.
        #[arg(long)]
        raw: bool,
        /// Command line, e.g. `input tap 700 1600` or `getprop ro.build.version.sdk`.
        #[arg(required = true, num_args = 1..)]
        command: Vec<String>,
    },

    /// Push a local file to the device.
    Push {
        /// Local source path.
        local: PathBuf,
        /// Remote destination path on the device.
        remote: String,
    },

    /// Pull a file from the device.
    Pull {
        /// Remote source path on the device.
        remote: String,
        /// Local destination path.
        local: PathBuf,
    },

    /// Manage and use the on-device agent (dex daemon over localabstract).
    Agent {
        #[command(subcommand)]
        cmd: AgentCmd,
    },

    /// stdio JSON-RPC tool layer for agent callers (ADR-007): MCP-style
    /// initialize → tools/list → tools/call, one message per line on
    /// stdin/stdout. stdout carries responses only; logs go to stderr.
    Serve {
        /// Agent's localabstract socket name.
        #[arg(long, default_value = AGENT_SOCKET)]
        socket: String,
        /// Local tcp port for the control forward (default: auto-pick).
        #[arg(long)]
        port: Option<u16>,
    },

    /// Eight-step doctor: adb → device → agent.jar → forward → HELLO → u2/atx conflict → inject probe → forward hygiene.
    /// Exits 0 when all checks pass; each failure prints a hint.
    Setup {
        /// Agent's localabstract socket name.
        #[arg(long, default_value = AGENT_SOCKET)]
        socket: String,
        /// Local tcp port for the check forward (default: auto-pick).
        #[arg(long)]
        port: Option<u16>,
        /// Push this local agent.jar when the remote copy is missing
        /// (default: the embedded jar — a bare checkout needs nothing).
        #[arg(long)]
        jar: Option<PathBuf>,
    },
}

/// Shared connect knobs for agent ops — single source for --port/--socket.
#[derive(Args)]
struct ConnectOpts {
    /// Local tcp port for the forward (default: auto-pick a free one).
    #[arg(long)]
    port: Option<u16>,
    /// Agent's localabstract socket name.
    #[arg(long, default_value = AGENT_SOCKET)]
    socket: String,
    /// Force reflash: during watchdog recovery, reinstall this agent.jar
    /// instead of relying on the on-device copy (M3 graded recovery —
    /// a missing remote jar falls back to the embedded build anyway).
    #[arg(long)]
    jar: Option<PathBuf>,
}

/// Selector flags shared by `exists`/`query` — all exact-match, ANDed.
#[derive(Args)]
struct SelectorOpts {
    /// Exact text.
    #[arg(long)]
    text: Option<String>,
    /// Exact resource-id.
    #[arg(long)]
    id: Option<String>,
    /// Exact content-desc.
    #[arg(long)]
    desc: Option<String>,
    /// Class name (FQN exact or simple-name tail match).
    #[arg(long)]
    class: Option<String>,
    /// Owning package, exact.
    #[arg(long)]
    pkg: Option<String>,
}

impl SelectorOpts {
    fn to_selector(&self) -> pilotdroid_proto::payload::Selector {
        pilotdroid_proto::payload::Selector {
            text: self.text.clone(),
            id: self.id.clone(),
            desc: self.desc.clone(),
            class: self.class.clone(),
            pkg: self.pkg.clone(),
            ..Default::default()
        }
    }
}

/// CLI usage-stats window resolution — mirrors serve-side usage_window
/// semantics: explicit begin/end wins, otherwise `days` lookback (default 7,
/// clamped 1..=30 since wider windows outrun upstream retention).
fn resolve_usage_window(
    days: Option<i64>,
    begin_ms: Option<i64>,
    end_ms: Option<i64>,
    now: i64,
) -> Result<(i64, i64)> {
    let (b, e) = match (begin_ms, end_ms) {
        (Some(b), Some(e)) => (b, e),
        (None, None) => {
            let d = days.unwrap_or(7);
            if !(1..=30).contains(&d) {
                bail!("--days must be 1..=30, got {d} — wider windows outrun usagestats retention");
            }
            (now - d * 86_400_000, now)
        }
        _ => bail!("--begin-ms and --end-ms must be given together"),
    };
    if e <= b {
        bail!("end_ms ({e}) must exceed begin_ms ({b})");
    }
    Ok((b, e))
}

fn keycode_for(key: &str) -> Result<u32> {
    if let Ok(n) = key.parse::<u32>() {
        return Ok(n);
    }
    let code = match key.to_ascii_lowercase().as_str() {
        "home" => 3,
        "back" => 4,
        "recent" | "recents" => 187,
        "power" => 26,
        "volume_up" => 24,
        "volume_down" => 25,
        "menu" => 82,
        "search" => 84,
        "enter" => 66,
        "del" => 67,
        other => anyhow::bail!(
            "unknown key '{other}' — use a numeric KEYCODE or one of: home back recent power volume_up volume_down menu search enter del"
        ),
    };
    Ok(code)
}

#[derive(Subcommand)]
enum AgentCmd {
    /// Push the agent jar to the device (/data/local/tmp/pilotdroid/agent.jar).
    Install {
        /// Local agent.jar (dex) built from agent/java. Optional — the
        /// embedded jar (AGENT_JAR_BYTES) is pushed when omitted.
        jar: Option<PathBuf>,
    },
    /// Launch the agent daemon (setsid + app_process, survives shell exit).
    Start,
    /// Kill the agent daemon (pkill by class name).
    Stop,
    /// Tap at (x, y) through the agent — forward + HELLO + INJECT.
    Tap {
        x: f32,
        y: f32,
        /// Don't wait for the inject to finish on the device (async).
        #[arg(long)]
        nowait: bool,
        #[command(flatten)]
        conn: ConnectOpts,
    },
    /// Dump the UI hierarchy XML through the agent.
    Dump {
        #[command(flatten)]
        conn: ConnectOpts,
    },
    /// Take a screenshot through the agent and save it.
    Shot {
        /// Output path for the image.
        #[arg(short, long, default_value = "pilotdroid-shot.jpg")]
        output: PathBuf,
        /// JPEG quality 1-100.
        #[arg(long, default_value_t = 80)]
        quality: u8,
        /// Downscale factor (0,1] applied on-device before encoding.
        #[arg(long)]
        scale: Option<f32>,
        #[command(flatten)]
        conn: ConnectOpts,
    },
    /// Probe whether usage statistics (UsageStatsManager) are reachable —
    /// diagnostics surface, per-user (user 0) visibility.
    UsageAccess {
        #[command(flatten)]
        conn: ConnectOpts,
    },
    /// Per-day app usage statistics (PRIVACY-SENSITIVE: foreground/visible
    /// time, launch counts) as JSON — diagnostics surface. partial:true means
    /// upstream retention truncated the window; never read absence as non-use.
    UsageStats {
        /// Lookback window in days, 1-30 (default 7; ignored with --begin-ms/--end-ms).
        #[arg(long)]
        days: Option<i64>,
        /// Window start, epoch ms (requires --end-ms).
        #[arg(long)]
        begin_ms: Option<i64>,
        /// Window end, epoch ms (requires --begin-ms).
        #[arg(long)]
        end_ms: Option<i64>,
        /// Package filter, comma-separated exact names.
        #[arg(long)]
        packages: Option<String>,
        #[command(flatten)]
        conn: ConnectOpts,
    },
    /// Launch an app: monkey -p pkg (or am start -n pkg/activity). Pure adb —
    /// no agent connection needed.
    AppStart {
        pkg: String,
        /// Optional activity (pkg/activity form).
        #[arg(long)]
        activity: Option<String>,
    },
    /// Force-stop an app (am force-stop). Pure adb.
    AppStop { pkg: String },
    /// Foreground app {package,activity} from dumpsys window. Pure adb.
    AppCurrent,
    /// Press a key by name (home/back/recent/power/volume_up/volume_down/
    /// menu/search/enter/del) or numeric KEYCODE.
    Press {
        key: String,
        #[arg(long)]
        meta: Option<u32>,
        #[command(flatten)]
        conn: ConnectOpts,
    },
    /// Set text on the focused editable node (ACTION_SET_TEXT — native
    /// Unicode, no IME needed).
    SetText {
        text: String,
        /// Clear existing text first (default true).
        #[arg(long, default_value_t = true)]
        clear: bool,
        #[command(flatten)]
        conn: ConnectOpts,
    },
    /// Node existence check — exits 0 and prints {"found":true|false}.
    Exists {
        #[command(flatten)]
        sel: SelectorOpts,
        #[command(flatten)]
        conn: ConnectOpts,
    },
    /// Query nodes by selector, print structured JSON.
    Query {
        #[command(flatten)]
        sel: SelectorOpts,
        #[command(flatten)]
        conn: ConnectOpts,
    },
    /// Session-mode bench: N iterations of one op over a single persistent
    /// connection — measures amortized latency (docs/02 §4.6 口径).
    Bench {
        /// Iterations.
        n: u32,
        /// Op to measure.
        #[arg(long, default_value = "tap")]
        op: BenchOp,
        /// Tap coordinates.
        #[arg(long, default_value_t = 700.0)]
        x: f32,
        #[arg(long, default_value_t = 1600.0)]
        y: f32,
        /// Fire-and-forget injects (NOACK flag, no response frame).
        #[arg(long)]
        noack: bool,
        #[command(flatten)]
        conn: ConnectOpts,
    },
    /// Media-channel frame stream (docs/02 §4.8): STREAM_CTRL start, recv
    /// JPEG frames on the second socket until --duration or stream end,
    /// then stop. Prints stats JSON; --out also writes frames to disk.
    Stream {
        /// Target fps (agent default 5).
        #[arg(long)]
        fps: Option<u8>,
        /// Downscale factor (0,1] (agent default 0.5).
        #[arg(long)]
        scale: Option<f32>,
        /// JPEG quality 1-100 (agent default 70).
        #[arg(long)]
        quality: Option<u8>,
        /// Max seconds to receive (default 10).
        #[arg(long, default_value_t = 10)]
        duration: u64,
        /// Directory to write `frame_{seq}.jpg` into (omit = stats only).
        #[arg(long)]
        out: Option<PathBuf>,
        #[command(flatten)]
        conn: ConnectOpts,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum BenchOp {
    Ping,
    Tap,
    Dump,
    Shot,
}

/// Resolve `--device`, falling back to the sole ready device.
fn resolve_serial(cli: &Cli, adb: &mut impl AdbTransport) -> Result<String> {
    if let Some(serial) = &cli.device {
        return Ok(serial.clone());
    }
    let ready: Vec<_> = adb
        .list_devices()?
        .into_iter()
        .filter(|d| d.is_ready())
        .collect();
    match ready.len() {
        0 => bail!("no device is ready (check `adb devices`)"),
        1 => Ok(ready[0].serial.clone()),
        _ => bail!(
            "multiple devices ready ({}) — pick one with -s <serial>",
            ready
                .iter()
                .map(|d| d.serial.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// Connect through `ConnectOpts` — always the graded watchdog path: a dead
/// daemon is revived by zero-copy restart; `--jar` forces a reflash (a
/// missing remote jar falls back to the embedded build automatically).
fn connect_opts(
    adb: &mut impl AdbTransport,
    serial: &str,
    conn: &ConnectOpts,
) -> Result<(pilotdroid_agent::AgentClient, u16)> {
    agent::connect_or_recover(adb, serial, conn.port, &conn.socket, conn.jar.as_deref())
}

/// POSIX single-quote an argument for remote `sh -c` parsing. Without this,
/// `shell echo "a b"` arrives as `echo a b` — the remote splits on spaces and
/// argv semantics are lost. `'` itself becomes `'\''`, safe for any arg.
fn sh_quote(arg: &str) -> String {
    format!("'{}'", arg.replace('\'', "'\\''"))
}

fn build_shell_command(args: &[String]) -> String {
    args.iter()
        .map(|a| sh_quote(a))
        .collect::<Vec<_>>()
        .join(" ")
}

fn main() -> Result<()> {
    // SIGTERM/SIGINT forward cleanup(§118 泄漏链根治泄源②):ctrlc handler
    // 跑在独立常线程(非信号上下文,shell-out 合法)——按注册表逐条
    // `adb forward --remove` 后退出。Drop 在信号死亡下不执行,这是唯一
    // 兜底;kill -9 仍不可覆盖(tag sweep 所有)。best-effort:清理失败
    // 不影响退出码语义——进程本就已死,孤儿由 setup 扫描/tag sweep 兜。
    let _ = ctrlc::set_handler(|| {
        if let Ok(v) = pilotdroid_agent::forward_registry().lock() {
            for (serial, port) in v.iter() {
                let _ = std::process::Command::new("adb")
                    .args(["-s", serial, "forward", "--remove", &format!("tcp:{port}")])
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status();
            }
        }
        std::process::exit(130);
    });
    let mut cli = Cli::parse();
    // `-s` wins; PILOTDROID_SERIAL is the ambient fallback (the var
    // docs/mcp/server.json advertises to MCP clients).
    if cli.device.is_none() {
        cli.device = std::env::var("PILOTDROID_SERIAL")
            .ok()
            .filter(|s| !s.is_empty());
    }
    let mut adb = match AdbClient::at(cli.adb_port) {
        Ok(a) => a,
        Err(e) => {
            if matches!(cli.cmd, Cmd::Setup { .. }) {
                // Doctor must still emit its step report: try waking the
                // server once, else degrade to the unreachable report.
                match setup::adb_transport_or_start_server(cli.adb_port) {
                    Some(a) => a,
                    None => {
                        let bin_ok = std::process::Command::new("adb")
                            .arg("version")
                            .output()
                            .map(|o| o.status.success())
                            .unwrap_or(false);
                        setup::run_unreachable(bin_ok)?;
                        unreachable!()
                    }
                }
            } else {
                return Err(e).context("connecting to adb server (is `adb` running?)");
            }
        }
    };

    match &cli.cmd {
        Cmd::Devices => {
            for d in adb.list_devices()? {
                println!("{}\t{}", d.serial, d.state);
            }
        }
        Cmd::Shell { command, raw } => {
            let serial = resolve_serial(&cli, &mut adb)?;
            let line = if *raw {
                command.join(" ")
            } else {
                build_shell_command(command)
            };
            let out = adb.shell(&serial, &line)?;
            print!("{}", String::from_utf8_lossy(&out.stdout));
            if !out.stderr.is_empty() {
                eprint!("{}", String::from_utf8_lossy(&out.stderr));
            }
            if let Some(code) = out.exit_code {
                std::process::exit(code);
            }
        }
        Cmd::Push { local, remote } => {
            let serial = resolve_serial(&cli, &mut adb)?;
            adb.push(&serial, local, remote)
                .with_context(|| format!("pushing {} -> {}", local.display(), remote))?;
            eprintln!("pushed {} -> {}:{}", local.display(), serial, remote);
        }
        Cmd::Pull { remote, local } => {
            let serial = resolve_serial(&cli, &mut adb)?;
            adb.pull(&serial, remote, local)
                .with_context(|| format!("pulling {} -> {}", remote, local.display()))?;
            eprintln!("pulled {}:{} -> {}", serial, remote, local.display());
        }
        Cmd::Serve { socket, port } => {
            // Soft resolution: an explicit -s binds; otherwise exactly one
            // ready device auto-binds. Zero/multiple devices (or an
            // unreachable adb) starts UNBOUND instead of dying — the MCP
            // process stays up for list_devices/select_device, and every
            // other tool errors with guidance until the client picks one.
            // Hard-failing here was the other half of the M32 pain: a
            // config with no serial binding became a dead server whenever
            // the wrong number of phones was plugged in.
            let serial = match &cli.device {
                Some(se) => Some(se.clone()),
                None => match adb.list_devices() {
                    Ok(devs) => {
                        let ready: Vec<_> = devs.into_iter().filter(|d| d.is_ready()).collect();
                        match ready.len() {
                            1 => Some(ready[0].serial.clone()),
                            n => {
                                eprintln!(
                                    "pilotdroid-serve: {n} ready devices — starting unbound; \
                                     use list_devices + select_device to pick one"
                                );
                                None
                            }
                        }
                    }
                    Err(e) => {
                        eprintln!(
                            "pilotdroid-serve: adb enumeration failed ({e}) — starting unbound"
                        );
                        None
                    }
                },
            };
            let socket = socket.clone();
            let port = *port;
            let adb_port = cli.adb_port;
            let stdin = std::io::stdin();
            let mut stdout = std::io::stdout();
            // Session on demand: initialize tries once (for agentVer),
            // first tools/call retries. A fresh AdbClient per attempt —
            // a failed connect must not consume the transport.
            // `BufReader::new(stdin)` (not stdin.lock) — the serve loop
            // spawns a reader thread for timed wakeups while push-armed
            // watchers exist; StdinLock borrows and isn't 'static.
            // connect(&serial) — serve owns the current target device
            // (select_device rebinds it); the closure just dials what it
            // is given. list_devs backs the device-free list_devices tool.
            serve::run(
                std::io::BufReader::new(stdin),
                &mut stdout,
                serial.clone(),
                move |se: &str| {
                    let adb = AdbClient::at(adb_port)
                        .context("connecting to adb server (is `adb` running?)")?;
                    pilotdroid_agent::Device::with_transport(adb, se.to_string())
                        .session_opts(port, &socket)
                        .map_err(Into::into)
                },
                move || {
                    let mut adb = AdbClient::at(adb_port)
                        .context("connecting to adb server (is `adb` running?)")?;
                    Ok(adb
                        .list_devices()?
                        .into_iter()
                        .map(|d| (d.serial, d.state))
                        .collect())
                },
                // push/pull mint their own agent-free transport — adb
                // sync frames need no live session (serve.rs sync_tool).
                move || {
                    AdbClient::at(adb_port).context("connecting to adb server (is `adb` running?)")
                },
            )?;
        }
        Cmd::Setup { socket, port, jar } => {
            setup::run(adb, cli.device.clone(), jar.clone(), *port, socket)?;
        }
        Cmd::Agent { cmd } => {
            let serial = resolve_serial(&cli, &mut adb)?;
            match cmd {
                AgentCmd::Install { jar } => {
                    let local = match jar {
                        Some(j) => j.clone(),
                        None => pilotdroid_agent::embedded_jar_path()?,
                    };
                    AgentManager::new(&mut adb).install(&serial, &local)?;
                    eprintln!(
                        "installed {} -> {}:{}",
                        local.display(),
                        serial,
                        pilotdroid_agent::AGENT_JAR_REMOTE
                    );
                }
                AgentCmd::Start => {
                    AgentManager::new(&mut adb).start(&serial)?;
                    eprintln!("agent daemon launched on {serial} (log: /data/local/tmp/pilotdroid/agent.log)");
                }
                AgentCmd::Stop => {
                    AgentManager::new(&mut adb).stop(&serial)?;
                    eprintln!("agent daemon stopped on {serial}");
                }
                AgentCmd::Tap { x, y, nowait, conn } => {
                    let (mut client, port) = connect_opts(&mut adb, &serial, conn)?;
                    let res = agent::tap(&mut client, *x, *y, !nowait);
                    let disc = agent::disconnect(&mut adb, &serial, port);
                    let (ack, ms) = res?;
                    disc?;
                    println!(
                        "{{\"op\":\"tap\",\"x\":{x},\"y\":{y},\"ok\":{},\"events\":{},\"device_ms\":{},\"rtt_ms\":{ms:.1}}}",
                        ack.ok, ack.events, ack.ms
                    );
                }
                AgentCmd::Dump { conn } => {
                    let (mut client, port) = connect_opts(&mut adb, &serial, conn)?;
                    let res = agent::dump(&mut client);
                    let disc = agent::disconnect(&mut adb, &serial, port);
                    let (xml, ms) = res?;
                    disc?;
                    print!("{xml}");
                    eprintln!("dump rtt_ms={ms:.1}");
                }
                AgentCmd::Shot {
                    output,
                    quality,
                    scale,
                    conn,
                } => {
                    let (mut client, port) = connect_opts(&mut adb, &serial, conn)?;
                    let res = agent::shot(&mut client, "jpeg", *quality, *scale);
                    let disc = agent::disconnect(&mut adb, &serial, port);
                    let (fmt, bytes, ms) = res?;
                    disc?;
                    std::fs::write(output, &bytes)
                        .with_context(|| format!("writing {}", output.display()))?;
                    println!(
                        "{{\"op\":\"shot\",\"format\":\"{fmt}\",\"bytes\":{},\"rtt_ms\":{ms:.1},\"path\":\"{}\"}}",
                        bytes.len(),
                        output.display()
                    );
                }
                AgentCmd::UsageAccess { conn } => {
                    let (mut client, port) = connect_opts(&mut adb, &serial, conn)?;
                    let res = client.usage_access();
                    let disc = agent::disconnect(&mut adb, &serial, port);
                    let ack = res?;
                    disc?;
                    println!("{}", serde_json::to_string(&ack)?);
                }
                AgentCmd::UsageStats {
                    days,
                    begin_ms,
                    end_ms,
                    packages,
                    conn,
                } => {
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis() as i64)
                        .unwrap_or(0);
                    let (b, e) = resolve_usage_window(*days, *begin_ms, *end_ms, now)?;
                    let pkgs = packages.as_ref().map(|cs| {
                        cs.split(',')
                            .map(|x| x.trim().to_string())
                            .filter(|x| !x.is_empty())
                            .collect()
                    });
                    let (mut client, port) = connect_opts(&mut adb, &serial, conn)?;
                    let res = client.usage_stats(b, e, pkgs);
                    let disc = agent::disconnect(&mut adb, &serial, port);
                    let ack = res?;
                    disc?;
                    println!("{}", serde_json::to_string(&ack)?);
                }
                AgentCmd::AppStart { pkg, activity } => {
                    pilotdroid_agent::Device::with_transport(&mut adb, &serial)
                        .app_start(pkg, activity.as_deref())?;
                    println!("{{\"op\":\"app_start\",\"pkg\":\"{}\",\"ok\":true}}", pkg);
                }
                AgentCmd::AppStop { pkg } => {
                    pilotdroid_agent::Device::with_transport(&mut adb, &serial).app_stop(pkg)?;
                    println!("{{\"op\":\"app_stop\",\"pkg\":\"{}\",\"ok\":true}}", pkg);
                }
                AgentCmd::AppCurrent => {
                    let cur = pilotdroid_agent::Device::with_transport(&mut adb, &serial)
                        .app_current()?;
                    match cur {
                        Some((pkg, act)) => {
                            println!("{{\"package\":\"{}\",\"activity\":\"{}\"}}", pkg, act)
                        }
                        None => println!("{{}}"),
                    }
                }
                AgentCmd::Press { key, meta, conn } => {
                    let code = keycode_for(key)?;
                    let (mut client, port) = connect_opts(&mut adb, &serial, conn)?;
                    let res = client.press(code, *meta);
                    let disc = agent::disconnect(&mut adb, &serial, port);
                    let ack = res?;
                    disc?;
                    println!(
                        "{{\"op\":\"press\",\"key\":\"{}\",\"keycode\":{},\"ok\":{},\"events\":{}}}",
                        key, code, ack.ok, ack.events
                    );
                }
                AgentCmd::SetText { text, clear, conn } => {
                    let (mut client, port) = connect_opts(&mut adb, &serial, conn)?;
                    let res = client.set_text(text, *clear);
                    let disc = agent::disconnect(&mut adb, &serial, port);
                    res?;
                    disc?;
                    println!("{{\"op\":\"set_text\",\"ok\":true}}");
                }
                AgentCmd::Exists { sel, conn } => {
                    let (mut client, port) = connect_opts(&mut adb, &serial, conn)?;
                    let res = client.exists(sel.to_selector());
                    let disc = agent::disconnect(&mut adb, &serial, port);
                    let found = res?;
                    disc?;
                    println!("{{\"found\":{}}}", found);
                }
                AgentCmd::Query { sel, conn } => {
                    let (mut client, port) = connect_opts(&mut adb, &serial, conn)?;
                    let res = client.query(pilotdroid_proto::payload::QueryReq {
                        selector: sel.to_selector(),
                        attrs: None,
                    });
                    let disc = agent::disconnect(&mut adb, &serial, port);
                    let ack = res?;
                    disc?;
                    println!("{}", serde_json::to_string(&ack)?);
                }
                AgentCmd::Bench {
                    n,
                    op,
                    x,
                    y,
                    noack,
                    conn,
                } => {
                    let (mut client, port) = connect_opts(&mut adb, &serial, conn)?;
                    let kind = match op {
                        BenchOp::Ping => agent::BenchKind::Ping,
                        BenchOp::Tap => agent::BenchKind::Tap,
                        BenchOp::Dump => agent::BenchKind::Dump,
                        BenchOp::Shot => agent::BenchKind::Shot,
                    };
                    let res = agent::bench(&mut client, kind, *n, *x, *y, *noack);
                    let disc = agent::disconnect(&mut adb, &serial, port);
                    let ms = res?;
                    disc?;
                    let mean = ms.iter().sum::<f64>() / ms.len() as f64;
                    let list = ms
                        .iter()
                        .map(|v| format!("{v:.1}"))
                        .collect::<Vec<_>>()
                        .join(",");
                    println!(
                        "{{\"op\":\"{op:?}\",\"n\":{n},\"noack\":{noack},\"mean_ms\":{mean:.1},\"p50_ms\":{:.1},\"p95_ms\":{:.1},\"min_ms\":{:.1},\"ms\":[{list}]}}",
                        agent::percentile(&ms, 50.0),
                        agent::percentile(&ms, 95.0),
                        agent::percentile(&ms, 0.0),
                    );
                }
                AgentCmd::Stream {
                    fps,
                    scale,
                    quality,
                    duration,
                    out,
                    conn,
                } => {
                    let (mut client, port) = connect_opts(&mut adb, &serial, conn)?;
                    let opts = agent::StreamOpts {
                        fps: *fps,
                        scale: *scale,
                        quality: *quality,
                        duration: std::time::Duration::from_secs(*duration),
                        out: out.clone(),
                    };
                    let res = agent::stream_session(&mut adb, &serial, &mut client, &opts);
                    let disc = agent::disconnect(&mut adb, &serial, port);
                    let rep = res?;
                    disc?;
                    let fps_actual =
                        rep.stats.frames as f64 / rep.elapsed.as_secs_f64().max(f64::EPSILON);
                    println!(
                        "{{\"op\":\"stream\",\"frames\":{},\"elapsed_ms\":{:.0},\"fps_actual\":{fps_actual:.1},\"bytes\":{},\"seq_gaps\":{},\"dropped\":{},\"frames_sent\":{}}}",
                        rep.stats.frames,
                        rep.elapsed.as_secs_f64() * 1e3,
                        rep.stats.bytes,
                        rep.stats.seq_gaps,
                        rep.stats.dropped,
                        rep.frames_sent,
                    );
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sh_quote_preserves_spaces_and_escapes_quote() {
        assert_eq!(sh_quote("hello world"), "'hello world'");
        assert_eq!(sh_quote("a'b"), "'a'\\''b'");
        assert_eq!(sh_quote(""), "''");
        assert_eq!(sh_quote("semi;rm -rf /"), "'semi;rm -rf /'");
    }

    #[test]
    fn build_command_quotes_each_arg() {
        // Regression (t4 review): multi-arg commands must not be re-split by
        // the remote shell. `printf '%s\n' "aa bb" c` must produce two lines.
        let cmd =
            build_shell_command(&["printf".into(), "%s\\n".into(), "aa bb".into(), "c".into()]);
        assert_eq!(cmd, "'printf' '%s\\n' 'aa bb' 'c'");
    }
}

#[cfg(test)]
mod cli_align_tests {
    use super::*;

    #[test]
    fn keycode_name_and_numeric() {
        assert_eq!(keycode_for("home").unwrap(), 3);
        assert_eq!(keycode_for("back").unwrap(), 4);
        assert_eq!(keycode_for("ENTER").unwrap(), 66);
        assert_eq!(keycode_for("recents").unwrap(), 187);
        assert_eq!(keycode_for("4").unwrap(), 4);
        assert_eq!(keycode_for("229").unwrap(), 229);
        let err = keycode_for("bogus").unwrap_err().to_string();
        assert!(err.contains("unknown key"), "{err}");
    }

    #[test]
    fn selector_opts_and_semantics() {
        let sel = SelectorOpts {
            text: Some("设置".into()),
            id: None,
            desc: Some("x".into()),
            class: None,
            pkg: None,
        }
        .to_selector();
        assert_eq!(sel.text.as_deref(), Some("设置"));
        assert_eq!(sel.desc.as_deref(), Some("x"));
        assert!(sel.id.is_none() && sel.class.is_none() && sel.pkg.is_none());
    }

    #[test]
    fn usage_window_cli_validation() {
        let now = 1_000_000_000_000i64;
        // default: exactly 7d lookback ending now
        let (b, e) = resolve_usage_window(None, None, None, now).unwrap();
        assert_eq!((e - b, e), (7 * 86_400_000, now));
        // days honored
        let (b, e) = resolve_usage_window(Some(3), None, None, now).unwrap();
        assert_eq!(e - b, 3 * 86_400_000);
        // explicit window wins over days
        let (b, e) = resolve_usage_window(Some(5), Some(1000), Some(2000), now).unwrap();
        assert_eq!((b, e), (1000, 2000));
        // out-of-clamp days refused
        assert!(resolve_usage_window(Some(31), None, None, now).is_err());
        assert!(resolve_usage_window(Some(0), None, None, now).is_err());
        // single-sided begin/end refused
        assert!(resolve_usage_window(None, Some(1), None, now).is_err());
        assert!(resolve_usage_window(None, None, Some(2), now).is_err());
        // inverted/zero windows refused
        assert!(resolve_usage_window(None, Some(2000), Some(1000), now).is_err());
        assert!(resolve_usage_window(None, Some(1000), Some(1000), now).is_err());
    }
}
