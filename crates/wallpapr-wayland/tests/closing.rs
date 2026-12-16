use std::time::{Duration, Instant};
use wallpapr_wayland::{CLOSING_GRACE, ClosingWindows};

fn on(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| s.to_string()).collect()
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

#[test]
fn grace_is_three_seconds() {
    assert_eq!(CLOSING_GRACE, Duration::from_secs(3));
}

#[test]
fn closed_window_on_no_screen_is_kept_for_the_grace() {
    let t0 = Instant::now();
    let mut c = ClosingWindows::default();
    c.closed(7, on(&[]), t0);
    assert!(c.is_closing(7));
    assert!(c.due(t0 + ms(2999)).is_empty());
    assert_eq!(c.due(t0 + ms(3000)), vec![7]);
    assert!(!c.is_closing(7));
    assert!(c.due(t0 + ms(9000)).is_empty());
}

#[test]
fn closed_window_waits_for_every_screen_then_the_grace() {
    let t0 = Instant::now();
    let mut c = ClosingWindows::default();
    c.closed(7, on(&["eDP-1", "HDMI-A-2"]), t0);
    c.left(7, "eDP-1", t0 + ms(100));
    assert!(c.due(t0 + ms(10_000)).is_empty());
    c.left(7, "HDMI-A-2", t0 + ms(10_000));
    assert!(c.due(t0 + ms(12_999)).is_empty());
    assert_eq!(c.due(t0 + ms(13_000)), vec![7]);
}

#[test]
fn enter_after_close_adds_a_screen_to_wait_on() {
    let t0 = Instant::now();
    let mut c = ClosingWindows::default();
    c.closed(7, on(&["eDP-1"]), t0);
    assert!(c.entered(7, "HDMI-A-2", t0 + ms(50)));
    c.left(7, "eDP-1", t0 + ms(100));
    assert!(c.due(t0 + ms(5000)).is_empty());
    c.left(7, "HDMI-A-2", t0 + ms(5000));
    assert_eq!(c.due(t0 + ms(8000)), vec![7]);
}

#[test]
fn enter_for_an_open_window_is_not_closing() {
    let mut c = ClosingWindows::default();
    assert!(!c.entered(9, "eDP-1", Instant::now()));
    assert!(!c.is_closing(9));
}

#[test]
fn screen_that_stops_reporting_stops_holding_its_windows() {
    let t0 = Instant::now();
    let mut c = ClosingWindows::default();
    c.closed(7, on(&["eDP-1"]), t0);
    c.closed(8, on(&["eDP-1", "HDMI-A-2"]), t0);
    c.screen_done("eDP-1", t0 + ms(1000));
    assert_eq!(c.due(t0 + ms(4000)), vec![7]);
    assert!(c.is_closing(8));
}

#[test]
fn leave_for_an_open_window_changes_nothing() {
    let t0 = Instant::now();
    let mut c = ClosingWindows::default();
    c.left(9, "eDP-1", t0);
    assert!(!c.is_closing(9));
    assert!(c.due(t0 + ms(10_000)).is_empty());
}
