//! Needs the desktop session: run with WALLPAPR_LIVE=1.

#[test]
fn connects_and_lists_screens() {
    if std::env::var_os("WALLPAPR_LIVE").is_none() {
        println!("skipped: WALLPAPR_LIVE not set");
        return;
    }
    // SAFETY: the only test in this binary, before any EGL use.
    unsafe { wallpapr_render::device::restrict_egl_to_mesa() };
    let (_conn, _queue, desktop) = wallpapr_wayland::connect().unwrap();
    let screens = desktop.screens();
    assert!(!screens.is_empty(), "no screens");
    for s in &screens {
        assert!(!s.name.is_empty(), "{s:?}");
        assert!(s.size.0 > 0 && s.size.1 > 0, "{s:?}");
        assert!(s.scale > 0.0, "{s:?}");
    }
    println!("{screens:?}");
}
