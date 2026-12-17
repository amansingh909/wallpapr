//! Which windows are fullscreen, maximized or focused on each screen, from
//! COSMIC's window information.

use std::collections::{BTreeMap, BTreeSet};

const MAXIMIZED: u32 = 0;
const MINIMIZED: u32 = 1;
const ACTIVATED: u32 = 2;
const FULLSCREEN: u32 = 3;

/// What windows are doing on one screen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScreenWindows {
    pub fullscreen: bool,
    pub maximized: bool,
    /// The focused window is on this screen.
    pub focused_here: bool,
    /// The focused window is only on other screens.
    pub focus_elsewhere: bool,
}

#[derive(Debug, Clone, Default)]
struct Window {
    screens: BTreeSet<String>,
    maximized: bool,
    minimized: bool,
    activated: bool,
    fullscreen: bool,
    /// Counts for nothing, like Wallpapr's own window.
    ignored: bool,
}

/// Every window's states and screens, by window id.
#[derive(Debug, Clone, Default)]
pub struct WindowTracker {
    windows: BTreeMap<u32, Window>,
}

impl WindowTracker {
    /// A window's full state set (the protocol sends it whole each time).
    pub fn state(&mut self, id: u32, states: &[u32]) {
        let w = self.windows.entry(id).or_default();
        w.maximized = states.contains(&MAXIMIZED);
        w.minimized = states.contains(&MINIMIZED);
        w.activated = states.contains(&ACTIVATED);
        w.fullscreen = states.contains(&FULLSCREEN);
    }

    /// Makes a window count, or not, for every fact. Wallpapr's own window
    /// is ignored, so adjusting a wallpaper never pauses it.
    pub fn ignore(&mut self, id: u32, ignored: bool) {
        self.windows.entry(id).or_default().ignored = ignored;
    }

    pub fn is_ignored(&self, id: u32) -> bool {
        self.windows.get(&id).is_some_and(|w| w.ignored)
    }

    pub fn output_enter(&mut self, id: u32, screen: &str) {
        self.windows
            .entry(id)
            .or_default()
            .screens
            .insert(screen.to_string());
    }

    pub fn output_leave(&mut self, id: u32, screen: &str) {
        if let Some(w) = self.windows.get_mut(&id) {
            w.screens.remove(screen);
        }
    }

    pub fn closed(&mut self, id: u32) {
        self.windows.remove(&id);
    }

    /// Forgets a screen that went away.
    pub fn screen_removed(&mut self, screen: &str) {
        for w in self.windows.values_mut() {
            w.screens.remove(screen);
        }
    }

    pub fn facts(&self, screen: &str) -> ScreenWindows {
        self.facts_where(screen, &|_| true)
    }

    /// Like [`WindowTracker::facts`], counting only windows `visible`
    /// accepts on this screen (the ones overlap reports place on the
    /// workspace being shown). Focus elsewhere counts every window.
    pub fn facts_where(&self, screen: &str, visible_here: &dyn Fn(u32) -> bool) -> ScreenWindows {
        let shown = || {
            self.windows
                .iter()
                .filter(|(_, w)| !w.minimized && !w.ignored)
        };
        let here = || {
            shown()
                .filter(|(id, w)| w.screens.contains(screen) && visible_here(**id))
                .map(|(_, w)| w)
        };
        let visible = || shown().map(|(_, w)| w);
        let focused_here = here().any(|w| w.activated);
        let focused_anywhere = visible().any(|w| w.activated && !w.screens.is_empty());
        let focused_on_screen = visible().any(|w| w.activated && w.screens.contains(screen));
        ScreenWindows {
            fullscreen: here().any(|w| w.fullscreen),
            maximized: here().any(|w| w.maximized),
            focused_here,
            focus_elsewhere: focused_anywhere && !focused_on_screen,
        }
    }
}
