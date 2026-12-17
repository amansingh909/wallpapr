//! `wallpaprd`: shows wallpapers behind the desktop on every screen.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use calloop::generic::Generic;
use calloop::signals::{Signal, Signals};
use calloop::timer::{TimeoutAction, Timer};
use calloop::{EventLoop, Interest, Mode, PostAction};
use wallpapr_ipc::Gpu;
use wallpapr_ipc::{IpcError, MAX_REQUEST, Reply, parse_request, socket_path};
use wallpapr_wayland::WaylandSource;
use wallpaprd::config::load as load_config;
use wallpaprd::service::{Paths, Service};

const POWER_POLL: Duration = Duration::from_secs(30);

/// Reads one request line from a client and writes the reply.
fn serve(svc: &mut Service, stream: UnixStream) {
    if stream.set_nonblocking(false).is_err()
        || stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .is_err()
        || stream
            .set_write_timeout(Some(Duration::from_secs(2)))
            .is_err()
    {
        return;
    }
    let mut line = String::new();
    let read = BufReader::new((&stream).take(MAX_REQUEST as u64 + 1)).read_line(&mut line);
    let reply = match read {
        Ok(_) => match parse_request(line.trim_end()) {
            Ok(req) => {
                tracing::debug!("request {req:?}");
                svc.handle(req)
            }
            Err(e) => Reply::err(e),
        },
        Err(e) => Reply::err(format!("reading the request: {e}")),
    };
    let mut out = serde_json::to_string(&reply)
        .unwrap_or_else(|_| "{\"ok\":false,\"message\":\"encoding failed\"}".into());
    out.push('\n');
    let _ = (&stream).write_all(out.as_bytes());
}

fn run() -> anyhow::Result<()> {
    let paths = Paths::from_env();
    let (config, config_error) = load_config(&paths.config, &paths.home);
    if let Some(e) = &config_error {
        tracing::warn!("config error, using defaults: {e}");
    }
    if config.gpu == Gpu::Integrated {
        // SAFETY: no other thread exists yet and EGL is not loaded.
        unsafe { wallpapr_render::device::restrict_egl_to_mesa() };
    }
    let sock = socket_path()?;
    let listener: UnixListener = match wallpapr_ipc::bind(&sock) {
        Ok(l) => l,
        Err(IpcError::AlreadyRunning(p)) => {
            anyhow::bail!("another wallpaprd is already running ({})", p.display())
        }
        Err(e) => return Err(e.into()),
    };
    listener.set_nonblocking(true)?;

    // Signals are blocked before any thread starts, so threads the GL
    // driver creates later inherit the mask.
    let mut event_loop: EventLoop<Service> = EventLoop::try_new()?;
    let handle = event_loop.handle();
    handle
        .insert_source(
            Signals::new(&[Signal::SIGTERM, Signal::SIGINT])?,
            |_, _, svc| {
                tracing::info!("stopping on a signal");
                svc.quit = true;
            },
        )
        .map_err(|e| anyhow::anyhow!("signals: {e}"))?;

    let (conn, queue, mut desktop) = wallpapr_wayland::connect()?;
    // The Wallpapr window never pauses a wallpaper, so changes show live.
    desktop.ignore_app(wallpapr_ipc::APP_ID);
    let mut svc = Service::new(paths, config, config_error, desktop)?;

    // Clicks in the top panel icon's menu arrive here from its own thread.
    let (tray_tx, tray_rx) = calloop::channel::channel();
    svc.set_tray_sender(tray_tx);
    handle
        .insert_source(tray_rx, |ev, _, svc: &mut Service| {
            if let calloop::channel::Event::Msg(action) = ev {
                svc.on_tray(action);
            }
        })
        .map_err(|e| anyhow::anyhow!("tray events: {e}"))?;

    handle
        .insert_source(
            WaylandSource::new(conn, queue),
            |_, queue, svc: &mut Service| queue.dispatch_pending(&mut svc.desktop),
        )
        .map_err(|e| anyhow::anyhow!("Wayland source: {e}"))?;
    handle
        .insert_source(
            Generic::new(listener, Interest::READ, Mode::Level),
            |_, listener, svc: &mut Service| {
                loop {
                    match listener.accept() {
                        Ok((stream, _)) => serve(svc, stream),
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                        Err(e) => {
                            tracing::warn!("accept: {e}");
                            break;
                        }
                    }
                }
                Ok(PostAction::Continue)
            },
        )
        .map_err(|e| anyhow::anyhow!("socket source: {e}"))?;
    handle
        .insert_source(
            Timer::from_duration(POWER_POLL),
            |_, _, svc: &mut Service| {
                svc.poll_power();
                TimeoutAction::ToDuration(POWER_POLL)
            },
        )
        .map_err(|e| anyhow::anyhow!("power timer: {e}"))?;
    // A charger plugged in or out is noticed at once; the timer above is
    // the fallback.
    match wallpaprd::power::uevent_socket() {
        Some(fd) => {
            handle
                .insert_source(
                    Generic::new(fd, Interest::READ, Mode::Level),
                    |_, fd, svc: &mut Service| {
                        if wallpaprd::power::drain_uevents(fd) {
                            svc.poll_power();
                        }
                        Ok(PostAction::Continue)
                    },
                )
                .map_err(|e| anyhow::anyhow!("power events: {e}"))?;
        }
        None => tracing::info!("no kernel power events; checking power every 30 s"),
    }

    for ev in svc.desktop.take_events() {
        tracing::debug!("{ev:?}");
    }
    svc.regroup();
    tracing::info!("wallpaprd running, socket {}", sock.display());
    let result = (|| -> anyhow::Result<()> {
        loop {
            for ev in svc.desktop.take_events() {
                svc.on_event(ev);
            }
            if svc.quit {
                return Ok(());
            }
            let now = Instant::now();
            svc.render_due(now);
            svc.sync_tray();
            let timeout = svc
                .next_wake(Instant::now())
                .map(|w| w.saturating_duration_since(Instant::now()));
            event_loop.dispatch(timeout, &mut svc)?;
        }
    })();
    svc.shutdown();
    let _ = std::fs::remove_file(&sock);
    result
}

const USAGE: &str = "Usage: wallpaprd [--version | --help]

The Wallpapr background service: draws the wallpapers. Control it with the
wallpapr command or the Wallpapr app.";

fn main() -> ExitCode {
    if let Some(arg) = std::env::args().nth(1) {
        return match arg.as_str() {
            "-V" | "--version" => {
                println!("wallpaprd {}", env!("CARGO_PKG_VERSION"));
                ExitCode::SUCCESS
            }
            "-h" | "--help" => {
                println!("{USAGE}");
                ExitCode::SUCCESS
            }
            other => {
                eprintln!("wallpaprd: unknown option {other}\n\n{USAGE}");
                ExitCode::FAILURE
            }
        };
    }
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_writer(std::io::stderr)
        .init();
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("wallpaprd: {e:#}");
            ExitCode::FAILURE
        }
    }
}
