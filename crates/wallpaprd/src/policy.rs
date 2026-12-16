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
