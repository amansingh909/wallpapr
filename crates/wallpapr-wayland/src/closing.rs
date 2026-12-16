//! Windows that closed while an overlap report still placed them on a
//! screen.
//!
//! COSMIC sends a window handle's `closed` first and, at its next overlap
//! refresh, `toplevel_leave` naming that same handle. If the handle was
//! destroyed in between, libwayland reads the leave as naming an unknown
//! object and drops the whole connection. So a closed window's handle is
//! kept until every screen whose report had it says it left, or stops
//! reporting.

use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Default)]
pub struct ClosingWindows {
    waiting: BTreeMap<u32, BTreeSet<String>>,
}

impl ClosingWindows {
    /// The window closed while the reports of `screens` had it. True when
    /// none did, so its handle can go now.
    pub fn closed(&mut self, id: u32, screens: impl IntoIterator<Item = String>) -> bool {
        let screens: BTreeSet<String> = screens.into_iter().collect();
        if screens.is_empty() {
            self.waiting.remove(&id);
            return true;
        }
        self.waiting.insert(id, screens);
        false
    }

    /// A screen's report said the window left. True when that was the last
    /// screen it waited on, so its handle can go now.
    pub fn left(&mut self, id: u32, screen: &str) -> bool {
        let Some(screens) = self.waiting.get_mut(&id) else {
            return false;
        };
        screens.remove(screen);
        if screens.is_empty() {
            self.waiting.remove(&id);
            return true;
        }
        false
    }

    /// A screen stopped reporting: its surface went or the screen did. The
    /// windows that waited only on it, whose handles can go now.
    pub fn screen_done(&mut self, screen: &str) -> Vec<u32> {
        let mut free = Vec::new();
        self.waiting.retain(|id, screens| {
            screens.remove(screen);
            if screens.is_empty() {
                free.push(*id);
                false
            } else {
                true
            }
        });
        free
    }

    pub fn is_closing(&self, id: u32) -> bool {
        self.waiting.contains_key(&id)
    }
}
