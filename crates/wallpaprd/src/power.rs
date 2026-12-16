//! Whether the laptop runs on battery, from `/sys/class/power_supply`.

use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PowerState {
    pub on_ac: bool,
    /// The system battery's charge, when there is one.
    pub battery_percent: Option<u8>,
}

fn read(dir: &Path, file: &str) -> Option<String> {
    std::fs::read_to_string(dir.join(file))
        .ok()
        .map(|s| s.trim().to_string())
}

/// Reads the power supplies under `root`. Batteries whose scope is
/// `Device` (a wireless mouse, a headset) are ignored. With no system
/// battery the machine counts as on AC.
pub fn read_power(root: &Path) -> PowerState {
    let mut mains: Option<bool> = None;
    let mut battery: Option<(u8, bool)> = None;
    let mut entries: Vec<_> = match std::fs::read_dir(root) {
        Ok(d) => d.flatten().map(|e| e.path()).collect(),
        Err(_) => Vec::new(),
    };
    entries.sort();
    for dir in entries {
        match read(&dir, "type").as_deref() {
            Some("Mains") => {
                let online = read(&dir, "online").as_deref() == Some("1");
                mains = Some(mains.unwrap_or(false) || online);
            }
            Some("Battery") => {
                if read(&dir, "scope").as_deref() == Some("Device") || battery.is_some() {
                    continue;
                }
                let Some(pct) = read(&dir, "capacity").and_then(|c| c.parse::<u16>().ok()) else {
                    continue;
                };
                let discharging = read(&dir, "status").as_deref() == Some("Discharging");
                battery = Some((pct.min(100) as u8, discharging));
            }
            _ => {}
        }
    }
    match battery {
        None => PowerState {
            on_ac: true,
            battery_percent: None,
        },
        Some((pct, discharging)) => PowerState {
            on_ac: mains.unwrap_or(!discharging),
            battery_percent: Some(pct),
        },
    }
}
