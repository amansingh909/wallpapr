use wallpapr_wayland::{OverlapTracker, Rect, covered_fraction};

fn r(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect { x, y, w, h }
}

#[test]
fn coverage_union_cases() {
    let s = (1920, 1080);
    assert_eq!(covered_fraction(s, &[]), 0.0);
    assert_eq!(covered_fraction(s, &[r(0, 0, 1920, 1080)]), 1.0);
    // A maximized window under a 32 px panel.
    assert_eq!(
        covered_fraction(s, &[r(0, 32, 1920, 1048), r(0, 0, 1920, 32)]),
        1.0
    );
    // Two tiled halves.
    assert_eq!(
        covered_fraction(s, &[r(0, 0, 960, 1080), r(960, 0, 960, 1080)]),
        1.0
    );
    // Overlapping windows count once.
    let f = covered_fraction(s, &[r(0, 0, 960, 1080), r(480, 0, 960, 1080)]);
    assert!((f - 0.75).abs() < 1e-6, "{f}");
    // Parts outside the screen are clipped.
    let f = covered_fraction(s, &[r(-960, 0, 1920, 1080)]);
    assert!((f - 0.5).abs() < 1e-6, "{f}");
    let f = covered_fraction(s, &[r(-100, -100, 50, 50), r(5000, 0, 10, 10)]);
    assert_eq!(f, 0.0);
    assert_eq!(covered_fraction((0, 0), &[r(0, 0, 10, 10)]), 0.0);
}

#[test]
fn tracker_updates_replace_rect() {
    let mut t = OverlapTracker::default();
    t.toplevel_enter(7, r(0, 0, 100, 100));
    t.toplevel_enter(7, r(0, 0, 1920, 1080));
    assert_eq!(t.rects(), vec![r(0, 0, 1920, 1080)]);
    t.toplevel_leave(7);
    assert!(t.rects().is_empty());
}

#[test]
fn closed_toplevel_removed() {
    let mut t = OverlapTracker::default();
    t.toplevel_enter(1, r(0, 0, 10, 10));
    t.toplevel_enter(2, r(10, 0, 10, 10));
    t.toplevel_closed(1);
    assert_eq!(t.rects(), vec![r(10, 0, 10, 10)]);
}

#[test]
fn background_layers_ignored() {
    let mut t = OverlapTracker::default();
    t.layer_enter("cosmic-bg", 0, r(0, 0, 1920, 1080));
    t.layer_enter("widgets", 1, r(0, 0, 1920, 1080));
    assert!(t.rects().is_empty());
    t.layer_enter("panel", 2, r(0, 0, 1920, 32));
    t.layer_enter("osd", 3, r(800, 500, 100, 50));
    assert_eq!(t.rects().len(), 2);
    t.layer_leave("panel");
    assert_eq!(t.rects(), vec![r(800, 500, 100, 50)]);
}

#[test]
fn leave_unknown_is_harmless() {
    let mut t = OverlapTracker::default();
    t.toplevel_leave(99);
    t.toplevel_closed(99);
    t.layer_leave("nothing");
    assert!(t.rects().is_empty());
}

#[test]
fn skipped_windows_cover_nothing() {
    let mut t = OverlapTracker::default();
    t.toplevel_enter(1, r(0, 0, 1920, 1080));
    t.toplevel_enter(2, r(10, 0, 10, 10));
    t.layer_enter("panel", 2, r(0, 0, 1920, 30));
    let rects = t.rects_except(&|id| id == 1);
    assert_eq!(rects, vec![r(10, 0, 10, 10), r(0, 0, 1920, 30)]);
    assert!(t.has_toplevel(1), "still known as on this workspace");
}
