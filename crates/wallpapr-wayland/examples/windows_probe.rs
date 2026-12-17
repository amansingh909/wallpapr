//! Prints, once a second, what windows are doing on each screen.
//!
//! `cargo run -p wallpapr-wayland --example windows_probe -- [seconds] [app id to ignore]`

use std::time::{Duration, Instant};

use wallpapr_wayland::calloop::EventLoop;
use wallpapr_wayland::{Desktop, WaylandSource, connect};

fn main() -> anyhow::Result<()> {
    let secs: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(10);
    // SAFETY: first thing in main, before any thread or EGL use.
    unsafe { wallpapr_render::device::restrict_egl_to_mesa() };
    let (conn, queue, desktop) = connect()?;
    let mut desktop = desktop;
    if let Some(app) = std::env::args().nth(2) {
        desktop.ignore_app(&app);
    }
    println!(
        "window information available: {}",
        desktop.has_window_info()
    );
    let mut event_loop: EventLoop<Desktop> = EventLoop::try_new()?;
    WaylandSource::new(conn, queue)
        .insert(event_loop.handle())
        .map_err(|e| anyhow::anyhow!("inserting the Wayland source: {e}"))?;
    let start = Instant::now();
    let mut next = start;
    while start.elapsed() < Duration::from_secs(secs) {
        event_loop.dispatch(Some(Duration::from_millis(100)), &mut desktop)?;
        let _ = desktop.take_events();
        if Instant::now() >= next {
            next += Duration::from_secs(1);
            let line: Vec<String> = desktop
                .screens()
                .iter()
                .map(|s| format!("{} {:?}", s.name, desktop.window_facts(&s.name)))
                .collect();
            println!("{:>3}s {}", start.elapsed().as_secs(), line.join(" | "));
            let apps: Vec<String> = desktop
                .window_apps()
                .into_iter()
                .map(|(a, ignored)| format!("{a} ignored={ignored}"))
                .collect();
            println!("     windows: {apps:?}");
        }
    }
    Ok(())
}
