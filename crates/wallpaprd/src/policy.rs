//! When a screen pauses, and how wallpapers run on battery.

use crate::config::{Config, PauseRules};
use crate::power::PowerState;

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
    rules: &PauseRules,
) -> Option<PauseReason> {
    if user_paused {
        return Some(PauseReason::User);
    }
    if rules.covered && covered >= rules.covered_fraction {
        return Some(PauseReason::Covered);
    }
    if rules.battery_below > 0
        && !power.on_ac
        && power
            .battery_percent
            .is_some_and(|p| p < rules.battery_below)
    {
        return Some(PauseReason::Battery(rules.battery_below));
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

pub fn profile(cfg: &Config, power: &PowerState) -> Profile {
    if power.on_ac {
        Profile {
            fps: cfg.fps,
            render_scale: 1.0,
            max_particles: None,
        }
    } else {
        Profile {
            fps: cfg.battery.fps,
            render_scale: cfg.battery.render_scale,
            max_particles: Some(cfg.battery.max_particles),
        }
    }
}
