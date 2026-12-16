//! Finding the GPUs and choosing which one to render on.

use std::path::{Path, PathBuf};

/// PCI vendor id of NVIDIA.
pub const NVIDIA: u32 = 0x10de;

/// One DRM render node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    /// For example `/dev/dri/renderD128`.
    pub render_node: PathBuf,
    pub vendor: u32,
    /// Whether this GPU drives the boot display (the one the desktop uses).
    pub boot_vga: bool,
    /// The kernel driver, for example `i915`.
    pub driver: String,
}

fn read_trim(p: &Path) -> Option<String> {
    std::fs::read_to_string(p)
        .ok()
        .map(|s| s.trim().to_string())
}

/// Reads `/sys/class/drm/renderD*`. Only sysfs is read; no device is opened.
pub fn list_devices() -> Vec<DeviceInfo> {
    let Ok(dir) = std::fs::read_dir("/sys/class/drm") else {
        return Vec::new();
    };
    let mut out: Vec<DeviceInfo> = dir
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            if !name.starts_with("renderD") {
                return None;
            }
            let dev = e.path().join("device");
            let vendor = read_trim(&dev.join("vendor"))
                .and_then(|v| u32::from_str_radix(v.trim_start_matches("0x"), 16).ok())
                .unwrap_or(0);
            let boot_vga = read_trim(&dev.join("boot_vga")).is_some_and(|v| v == "1");
            let driver = std::fs::read_link(dev.join("driver"))
                .ok()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
                .unwrap_or_default();
            Some(DeviceInfo {
                render_node: PathBuf::from("/dev/dri").join(&name),
                vendor,
                boot_vga,
                driver,
            })
        })
        .collect();
    out.sort_by(|a, b| a.render_node.cmp(&b.render_node));
    out
}

/// Chooses a device: the preferred render node if it is listed; else the
/// boot display GPU; else the first one that is not NVIDIA; NVIDIA only
/// when it is the only GPU.
pub fn pick_device(devices: &[DeviceInfo], preferred: Option<&Path>) -> Option<usize> {
    if let Some(p) = preferred
        && let Some(i) = devices.iter().position(|d| d.render_node == p)
    {
        return Some(i);
    }
    devices
        .iter()
        .position(|d| d.boot_vga && d.vendor != NVIDIA)
        .or_else(|| devices.iter().position(|d| d.vendor != NVIDIA))
        .or_else(|| (!devices.is_empty()).then_some(0))
}

/// Mesa's EGL driver description for GLVND.
pub const MESA_EGL_VENDOR: &str = "/usr/share/glvnd/egl_vendor.d/50_mesa.json";

/// Makes GLVND load only Mesa's EGL driver, so EGL on Wayland renders on
/// the compositor's GPU and the NVIDIA driver never opens its device. Does
/// nothing when `__EGL_VENDOR_LIBRARY_FILENAMES` is already set or Mesa's
/// file is missing.
///
/// # Safety
///
/// It calls `std::env::set_var`: call it before any other thread starts
/// and before EGL is loaded.
pub unsafe fn restrict_egl_to_mesa() {
    const VAR: &str = "__EGL_VENDOR_LIBRARY_FILENAMES";
    if std::env::var_os(VAR).is_none() && Path::new(MESA_EGL_VENDOR).is_file() {
        // SAFETY: the caller guarantees no other thread is running.
        unsafe { std::env::set_var(VAR, MESA_EGL_VENDOR) };
    }
}
