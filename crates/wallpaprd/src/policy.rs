//! When a screen pauses, and how wallpapers run on battery.

use std::collections::HashMap;

use wallpapr_wayland::DesktopEvent;

use crate::power::PowerState;
use wallpapr_ipc::{Action, BatteryAction, Settings};

/// How much of each screen windows hide, as the desktop last reported.
/// A screen that goes away forgets its value, so it starts uncovered when
/// it comes back.
#[derive(Debug, Clone, Default)]
pub struct Coverage(HashMap<String, f32>);

impl Coverage {
    pub fn apply(&mut self, ev: &DesktopEvent) {
        match ev {
            DesktopEvent::CoverageChanged(name, f) => {
                self.0.insert(name.clone(), *f);
            }
            DesktopEvent::ScreenRemoved(name) | DesktopEvent::SurfaceClosed(name) => {
                self.0.remove(name);
            }
            _ => {}
        }
    }

    /// Forgets a screen, for one whose surface is hidden.
    pub fn forget(&mut self, name: &str) {
        self.0.remove(name);
    }

    pub fn get(&self, name: &str) -> f32 {
        self.0.get(name).copied().unwrap_or(0.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PauseReason {
    User,
    Covered,
    /// On battery below this percent.
    Battery(u8),
}

impl std::fmt::Display for PauseReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PauseReason::User => f.write_str("paused by you"),
            PauseReason::Covered => f.write_str("covered by windows"),
            PauseReason::Battery(p) => write!(f, "battery below {p}%"),
        }
    }
}

/// Why a screen should not render now, if it should not. `covered` is the
/// fraction of the screen that windows hide.
pub fn pause_reason(
    user_paused: bool,
    covered: f32,
    power: &PowerState,
    s: &Settings,
) -> Option<PauseReason> {
    if user_paused {
        return Some(PauseReason::User);
    }
    if s.covered != Action::Run && covered >= s.covered_fraction {
        return Some(PauseReason::Covered);
    }
    if s.battery_below > 0
        && !power.on_ac
        && power.battery_percent.is_some_and(|p| p < s.battery_below)
    {
        return Some(PauseReason::Battery(s.battery_below));
    }
    None
}

/// How wallpapers run right now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Profile {
    pub fps: u32,
    /// Scenes render at this fraction of the screen size.
    pub render_scale: f32,
    pub max_particles: Option<u32>,
}

pub fn profile(s: &Settings, power: &PowerState) -> Profile {
    let particles_off = (!s.particles).then_some(0);
    if !power.on_ac && s.on_battery == BatteryAction::Saver {
        Profile {
            fps: s.saver.fps,
            render_scale: s.saver.render_scale,
            max_particles: particles_off.or(Some(s.saver.max_particles)),
        }
    } else {
        Profile {
            fps: s.fps,
            render_scale: s.render_scale,
            max_particles: particles_off,
        }
    }
}

/// What is true of one screen right now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenFacts {
    /// The fraction of the screen windows hide.
    pub coverage: f32,
    pub fullscreen: bool,
    pub maximized: bool,
    /// The focused window is on this screen.
    pub focused_here: bool,
    /// The focused window is on another screen.
    pub focus_elsewhere: bool,
    /// The desktop reports window states; without it the window rules
    /// cannot apply.
    pub window_info: bool,
}

/// Why a screen is paused or stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    User,
    LowBattery(u8),
    Battery,
    Fullscreen,
    Maximized,
    Covered,
    Focused,
    Unused,
}

impl std::fmt::Display for Reason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Reason::User => f.write_str("paused by you"),
            Reason::LowBattery(p) => write!(f, "battery below {p}%"),
            Reason::Battery => f.write_str("on battery"),
            Reason::Fullscreen => f.write_str("a window is fullscreen"),
            Reason::Maximized => f.write_str("a window is maximized"),
            Reason::Covered => f.write_str("covered by windows"),
            Reason::Focused => f.write_str("another app is focused"),
            Reason::Unused => f.write_str("you are using the other screen"),
        }
    }
}

/// What a screen does now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Run,
    Pause(Reason),
    Stop(Reason),
}

/// Applies every rule that holds for a screen; the strongest action wins,
/// and among equals the first in the order User, LowBattery, Battery,
/// Fullscreen, Maximized, Covered, Focused, Unused.
pub fn decide(f: &ScreenFacts, power: &PowerState, user_paused: bool, s: &Settings) -> Decision {
    let mut rules: Vec<(Action, Reason)> = Vec::new();
    if user_paused {
        rules.push((Action::Pause, Reason::User));
    }
    if !power.on_ac {
        if s.battery_below > 0 && power.battery_percent.is_some_and(|p| p < s.battery_below) {
            rules.push((Action::Pause, Reason::LowBattery(s.battery_below)));
        }
        match s.on_battery {
            BatteryAction::Pause => rules.push((Action::Pause, Reason::Battery)),
            BatteryAction::Stop => rules.push((Action::Stop, Reason::Battery)),
            BatteryAction::Run | BatteryAction::Saver => {}
        }
    }
    if f.window_info {
        if f.fullscreen {
            rules.push((s.fullscreen, Reason::Fullscreen));
        }
        if f.maximized {
            rules.push((s.maximized, Reason::Maximized));
        }
    }
    if f.coverage >= s.covered_fraction {
        rules.push((s.covered, Reason::Covered));
    }
    if f.window_info {
        if f.focused_here {
            rules.push((s.focused, Reason::Focused));
        }
        if f.focus_elsewhere && !f.focused_here {
            rules.push((s.unused_screen, Reason::Unused));
        }
    }
    // The first rule with the strongest action.
    let mut best: Option<(Action, Reason)> = None;
    for (a, r) in rules {
        if a > best.map_or(Action::Run, |b| b.0) {
            best = Some((a, r));
        }
    }
    match best {
        None => Decision::Run,
        Some((Action::Run, _)) => Decision::Run,
        Some((Action::Pause, r)) => Decision::Pause(r),
        Some((Action::Stop, r)) => Decision::Stop(r),
    }
}
