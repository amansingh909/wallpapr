//! Whether the laptop runs on battery, from `/sys/class/power_supply`, and
//! the kernel's device events that say when that may have changed.

use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::Path;

/// Whether a kernel device event (uevent) is about a power supply: a
/// charger plugged in or out, or a battery's charge changing.
pub fn is_power_event(msg: &[u8]) -> bool {
    // Kernel events start with "action@devpath"; udev's re-broadcasts
    // start with "libudev" and are skipped.
    if msg.starts_with(b"libudev")
        || !msg
            .split(|&b| b == 0)
            .next()
            .is_some_and(|h| h.contains(&b'@'))
    {
        return false;
    }
    msg.split(|&b| b == 0)
        .any(|f| f == b"SUBSYSTEM=power_supply")
}

/// A non-blocking socket that receives the kernel's device events, so a
/// charger change is noticed at once. `None` when it cannot be opened (the
/// periodic check still runs).
pub fn uevent_socket() -> Option<OwnedFd> {
    // SAFETY: plain socket calls; the descriptor is owned right after it
    // is created, and the address is a zeroed sockaddr_nl of its own size.
    unsafe {
        let fd = libc::socket(
            libc::AF_NETLINK,
            libc::SOCK_DGRAM | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK,
            libc::NETLINK_KOBJECT_UEVENT,
        );
        if fd < 0 {
            return None;
        }
        let owned = OwnedFd::from_raw_fd(fd);
        let mut addr: libc::sockaddr_nl = std::mem::zeroed();
        addr.nl_family = libc::AF_NETLINK as libc::sa_family_t;
        // Group 1: the kernel's own events.
        addr.nl_groups = 1;
        let bound = libc::bind(
            fd,
            (&raw const addr).cast::<libc::sockaddr>(),
            std::mem::size_of::<libc::sockaddr_nl>() as libc::socklen_t,
        );
        (bound == 0).then_some(owned)
    }
}

/// Reads every waiting event; true when any was about a power supply.
pub fn drain_uevents(fd: &OwnedFd) -> bool {
    let mut buf = [0u8; 8192];
    let mut any = false;
    loop {
        // SAFETY: the buffer is valid for its length; the socket does not
        // block.
        let n = unsafe { libc::recv(fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len(), 0) };
        if n <= 0 {
            break;
        }
        any |= is_power_event(&buf[..n as usize]);
    }
    any
}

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
