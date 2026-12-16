//! Shows a transparent background surface on every screen and prints how
//! much of each screen windows hide, once a second.
//!
//! `cargo run -p wallpapr-wayland --example overlap_probe -- [seconds]`

use std::collections::HashSet;
use std::time::{Duration, Instant};

use glow::HasContext;
use wallpapr_wayland::calloop::EventLoop;
use wallpapr_wayland::{Desktop, WaylandSource, connect};

fn main() -> anyhow::Result<()> {
    let secs: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(10);
    // SAFETY: first thing in main, before any thread or EGL use.
    unsafe { wallpapr_render::device::restrict_egl_to_mesa() };
    let (conn, queue, mut desktop) = connect()?;
    println!(
        "overlap reports available: {}",
        desktop.has_overlap_notify()
    );
    let names: Vec<String> = desktop.screens().into_iter().map(|s| s.name).collect();
    for n in &names {
        desktop.show(n, false)?;
    }
    let mut event_loop: EventLoop<Desktop> = EventLoop::try_new()?;
    WaylandSource::new(conn, queue)
        .insert(event_loop.handle())
        .map_err(|e| anyhow::anyhow!("inserting the Wayland source: {e}"))?;
    let start = Instant::now();
    let mut next_print = start + Duration::from_secs(1);
    let mut drawn: HashSet<String> = HashSet::new();
    while start.elapsed() < Duration::from_secs(secs) {
        event_loop.dispatch(Some(Duration::from_millis(100)), &mut desktop)?;
        for ev in desktop.take_events() {
            println!("  event: {ev:?}");
        }
        for n in &names {
            if !drawn.contains(n) && desktop.is_ready(n) {
                desktop.make_current(n)?;
                // SAFETY: the context is current on this screen's surface.
                unsafe {
                    desktop.gl().bind_framebuffer(glow::FRAMEBUFFER, None);
                    desktop.gl().clear_color(0.0, 0.0, 0.0, 0.0);
                    desktop.gl().clear(glow::COLOR_BUFFER_BIT);
                }
                desktop.present(n)?;
                drawn.insert(n.clone());
            }
        }
        if Instant::now() >= next_print {
            next_print += Duration::from_secs(1);
            let line: Vec<String> = names
                .iter()
                .map(|n| format!("{n} {:.3}", desktop.coverage(n)))
                .collect();
            println!(
                "{:>3}s covered: {}",
                start.elapsed().as_secs(),
                line.join("  ")
            );
        }
    }
    for n in &names {
        desktop.hide(n);
    }
    Ok(())
}
