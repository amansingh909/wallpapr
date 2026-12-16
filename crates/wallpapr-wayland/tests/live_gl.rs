//! Needs the desktop session: run with WALLPAPR_LIVE=1. One test per file:
//! it changes an environment variable before EGL loads.

use wallpapr_render::device::{NVIDIA, list_devices};

#[test]
fn gl_stays_off_nvidia() {
    if std::env::var_os("WALLPAPR_LIVE").is_none() {
        println!("skipped: WALLPAPR_LIVE not set");
        return;
    }
    // SAFETY: the only test in this binary, before any EGL use.
    unsafe { wallpapr_render::device::restrict_egl_to_mesa() };
    let (_conn, _queue, mut desktop) = wallpapr_wayland::connect().unwrap();
    desktop.make_current_none().unwrap();
    let node = desktop.gpu_node().expect("EGL names its device");
    println!("rendering on {node}");
    let devices = list_devices();
    let dev = devices
        .iter()
        .find(|d| d.render_node.to_string_lossy() == node)
        .expect("a listed render node");
    assert_ne!(dev.vendor, NVIDIA, "{node} is the NVIDIA GPU");
    let nvidia: Vec<String> = devices
        .iter()
        .filter(|d| d.vendor == NVIDIA)
        .map(|d| d.render_node.to_string_lossy().to_string())
        .collect();
    for fd in std::fs::read_dir("/proc/self/fd").unwrap().flatten() {
        if let Ok(target) = std::fs::read_link(fd.path()) {
            let t = target.to_string_lossy().to_string();
            assert!(!t.starts_with("/dev/nvidia"), "opened {t}");
            assert!(!nvidia.contains(&t), "opened {t}");
        }
    }
}
