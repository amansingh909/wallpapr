use wallpapr_wayland::{ScreenWindows, WindowTracker};

const MAXIMIZED: u32 = 0;
const MINIMIZED: u32 = 1;
const ACTIVATED: u32 = 2;
const FULLSCREEN: u32 = 3;

fn none() -> ScreenWindows {
    ScreenWindows::default()
}

#[test]
fn fullscreen_on_its_screen_only() {
    let mut t = WindowTracker::default();
    t.output_enter(1, "HDMI-A-2");
    t.state(1, &[FULLSCREEN]);
    assert!(t.facts("HDMI-A-2").fullscreen);
    assert_eq!(t.facts("eDP-1"), none());
}

#[test]
fn minimized_counts_for_nothing() {
    let mut t = WindowTracker::default();
    t.output_enter(1, "eDP-1");
    t.state(1, &[MAXIMIZED, MINIMIZED, ACTIVATED]);
    assert_eq!(t.facts("eDP-1"), none());
    assert_eq!(t.facts("HDMI-A-2"), none());
}

#[test]
fn focus_here_and_elsewhere() {
    let mut t = WindowTracker::default();
    t.output_enter(1, "eDP-1");
    t.state(1, &[ACTIVATED, MAXIMIZED]);
    t.output_enter(2, "HDMI-A-2");
    t.state(2, &[]);
    let laptop = t.facts("eDP-1");
    assert!(laptop.focused_here && laptop.maximized && !laptop.focus_elsewhere);
    let big = t.facts("HDMI-A-2");
    assert!(!big.focused_here && big.focus_elsewhere && !big.maximized);
    // Focus moves to the big screen's window.
    t.state(1, &[MAXIMIZED]);
    t.state(2, &[ACTIVATED]);
    assert!(t.facts("HDMI-A-2").focused_here);
    assert!(t.facts("eDP-1").focus_elsewhere);
}

#[test]
fn closed_window_forgotten() {
    let mut t = WindowTracker::default();
    t.output_enter(1, "eDP-1");
    t.state(1, &[FULLSCREEN, ACTIVATED]);
    t.closed(1);
    assert_eq!(t.facts("eDP-1"), none());
    assert_eq!(t.facts("HDMI-A-2"), none());
}

#[test]
fn leave_moves_window() {
    let mut t = WindowTracker::default();
    t.output_enter(1, "eDP-1");
    t.state(1, &[MAXIMIZED]);
    t.output_enter(1, "HDMI-A-2");
    t.output_leave(1, "eDP-1");
    assert!(!t.facts("eDP-1").maximized);
    assert!(t.facts("HDMI-A-2").maximized);
}

#[test]
fn window_on_two_screens_counts_on_both() {
    let mut t = WindowTracker::default();
    t.output_enter(1, "eDP-1");
    t.output_enter(1, "HDMI-A-2");
    t.state(1, &[ACTIVATED]);
    assert!(t.facts("eDP-1").focused_here);
    assert!(t.facts("HDMI-A-2").focused_here);
    assert!(!t.facts("eDP-1").focus_elsewhere);
}

#[test]
fn facts_where_ignores_hidden_windows() {
    let mut t = WindowTracker::default();
    t.output_enter(1, "eDP-1");
    t.state(1, &[MAXIMIZED]);
    t.output_enter(2, "eDP-1");
    t.state(2, &[FULLSCREEN]);
    // Only window 2 is on the visible workspace.
    let f = t.facts_where("eDP-1", &|id| id == 2);
    assert!(f.fullscreen && !f.maximized);
    let none_visible = t.facts_where("eDP-1", &|_| false);
    assert_eq!(none_visible, ScreenWindows::default());
}
