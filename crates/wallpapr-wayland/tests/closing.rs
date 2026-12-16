use wallpapr_wayland::ClosingWindows;

fn on(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| s.to_string()).collect()
}

#[test]
fn closed_window_on_no_screen_goes_at_once() {
    let mut c = ClosingWindows::default();
    assert!(c.closed(7, on(&[])));
    assert!(!c.is_closing(7));
}

#[test]
fn closed_window_waits_for_every_screen_to_report_it_left() {
    let mut c = ClosingWindows::default();
    assert!(!c.closed(7, on(&["eDP-1", "HDMI-A-2"])));
    assert!(c.is_closing(7));
    assert!(!c.left(7, "eDP-1"));
    assert!(c.is_closing(7));
    assert!(c.left(7, "HDMI-A-2"));
    assert!(!c.is_closing(7));
}

#[test]
fn screen_that_stops_reporting_frees_its_windows() {
    let mut c = ClosingWindows::default();
    assert!(!c.closed(7, on(&["eDP-1"])));
    assert!(!c.closed(8, on(&["eDP-1", "HDMI-A-2"])));
    assert_eq!(c.screen_done("eDP-1"), vec![7]);
    assert!(c.is_closing(8));
    assert!(c.left(8, "HDMI-A-2"));
    assert!(c.screen_done("HDMI-A-2").is_empty());
}

#[test]
fn leave_for_an_open_window_frees_nothing() {
    let mut c = ClosingWindows::default();
    assert!(!c.left(9, "eDP-1"));
}

#[test]
fn second_leave_does_not_free_twice() {
    let mut c = ClosingWindows::default();
    assert!(!c.closed(7, on(&["eDP-1"])));
    assert!(c.left(7, "eDP-1"));
    assert!(!c.left(7, "eDP-1"));
}
