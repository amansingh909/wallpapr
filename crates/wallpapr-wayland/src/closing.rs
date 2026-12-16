//! Window handles that closed but that an overlap report may still name.
//!
//! COSMIC sends a window handle's `closed` first and, at its next overlap
//! refresh, `toplevel_leave` naming that same handle on every report that
//! had it. A report object made after the close can also start with a
//! `toplevel_enter` for it. If the handle was destroyed before such an
//! event is read, libwayland reads it as naming an unknown object and
//! drops the whole connection.
//!
//! So a closed window's handle is kept while any screen's report still has
//! it, entered after the close included, and then for a quiet grace period
//! with no report naming it, before it is destroyed.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

/// How long a closed window's handle is kept after the last report that
/// named it.
pub const CLOSING_GRACE: Duration = Duration::from_secs(3);

#[derive(Debug)]
struct Closing {
    screens: BTreeSet<String>,
    quiet_since: Instant,
}

#[derive(Debug, Default)]
pub struct ClosingWindows {
    waiting: BTreeMap<u32, Closing>,
}

impl ClosingWindows {
    /// The window closed while the reports of `screens` had it.
    pub fn closed(&mut self, id: u32, screens: impl IntoIterator<Item = String>, now: Instant) {
        self.waiting.insert(
            id,
            Closing {
                screens: screens.into_iter().collect(),
                quiet_since: now,
            },
        );
    }

    /// A screen's report says the window entered. True when the window is
    /// closing: the report now has it, so it is waited on, and it must not
    /// count as covering the screen.
    pub fn entered(&mut self, id: u32, screen: &str, now: Instant) -> bool {
        let Some(c) = self.waiting.get_mut(&id) else {
            return false;
        };
        c.screens.insert(screen.to_string());
        c.quiet_since = now;
        true
    }

    /// A screen's report says the window left.
    pub fn left(&mut self, id: u32, screen: &str, now: Instant) {
        if let Some(c) = self.waiting.get_mut(&id) {
            c.screens.remove(screen);
            c.quiet_since = now;
        }
    }

    /// A screen stopped reporting: its surface went or the screen did.
    /// Events still on their way to its report object are dropped unread.
    pub fn screen_done(&mut self, screen: &str, now: Instant) {
        for c in self.waiting.values_mut() {
            if c.screens.remove(screen) {
                c.quiet_since = now;
            }
        }
    }

    pub fn is_closing(&self, id: u32) -> bool {
        self.waiting.contains_key(&id)
    }

    /// The windows no report has had for the grace period. They are no
    /// longer tracked; their handles can go now.
    pub fn due(&mut self, now: Instant) -> Vec<u32> {
        let mut free = Vec::new();
        self.waiting.retain(|id, c| {
            let done = c.screens.is_empty() && now.duration_since(c.quiet_since) >= CLOSING_GRACE;
            if done {
                free.push(*id);
            }
            !done
        });
        free
    }
}
