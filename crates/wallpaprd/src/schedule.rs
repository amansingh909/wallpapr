//! Which screens share a render, and when the next frame is due.

use std::path::PathBuf;
use std::time::{Duration, Instant};

/// A screen and the wallpaper it should show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenView {
    pub name: String,
    /// Pixels.
    pub size: (u32, u32),
    pub wallpaper: Option<PathBuf>,
}

/// Screens that share one render of one wallpaper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub wallpaper: PathBuf,
    /// The largest member's size; every member has the same shape.
    pub size: (u32, u32),
    pub screens: Vec<String>,
}

/// Groups screens by wallpaper and shape: screens of the same shape (within
/// 1%) share one render, sized for the largest. The render is scaled to
/// each screen.
pub fn group(screens: &[ScreenView]) -> Vec<Group> {
    let mut sorted: Vec<&ScreenView> = screens.iter().filter(|s| s.wallpaper.is_some()).collect();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    let mut groups: Vec<Group> = Vec::new();
    for s in sorted {
        let wp = s.wallpaper.clone().unwrap();
        match groups
            .iter_mut()
            .find(|g| g.wallpaper == wp && same_shape(g.size, s.size))
        {
            Some(g) => {
                g.screens.push(s.name.clone());
                if area(s.size) > area(g.size) {
                    g.size = s.size;
                }
            }
            None => groups.push(Group {
                wallpaper: wp,
                size: s.size,
                screens: vec![s.name.clone()],
            }),
        }
    }
    groups
}

fn area(size: (u32, u32)) -> u64 {
    size.0 as u64 * size.1 as u64
}

/// Aspect ratios within 1%, as the presenter fills a screen without
/// cropping.
pub fn same_shape(a: (u32, u32), b: (u32, u32)) -> bool {
    let ra = a.0.max(1) as f64 / a.1.max(1) as f64;
    let rb = b.0.max(1) as f64 / b.1.max(1) as f64;
    (ra / rb - 1.0).abs() <= 0.01
}

/// Shader time wraps at this many seconds so `f32` stays precise.
pub const TIME_WRAP: f64 = 3600.0;

/// A scene's clock. It advances only when a frame is drawn, so a pause
/// freezes the scene.
#[derive(Debug, Clone, Default)]
pub struct Clock {
    scene_time: f64,
    last: Option<Instant>,
}

impl Clock {
    /// Advances for a frame drawn at `now` and returns `(shader time,
    /// delta)`. The first delta is 1/30 s; later ones are kept between
    /// 1/240 and 0.1 s.
    pub fn tick(&mut self, now: Instant) -> (f64, f64) {
        let delta = match self.last {
            None => 1.0 / 30.0,
            Some(l) => now
                .saturating_duration_since(l)
                .as_secs_f64()
                .clamp(1.0 / 240.0, 0.1),
        };
        self.last = Some(now);
        self.scene_time = (self.scene_time + delta) % TIME_WRAP;
        (self.scene_time, delta)
    }
}

/// When to wake to draw next. Each item is an instance's last draw and
/// whether it has a ready, unpaused screen. `None` means nothing can draw:
/// sleep until an event arrives.
pub fn next_wake(instances: &[(Option<Instant>, bool)], fps: u32, now: Instant) -> Option<Instant> {
    let period = Duration::from_secs_f64(1.0 / fps.max(1) as f64);
    instances
        .iter()
        .filter(|(_, ready)| *ready)
        .map(|(last, _)| last.map_or(now, |l| (l + period).max(now)))
        .min()
}
