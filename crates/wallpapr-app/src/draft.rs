//! Settings edited on the page but not applied yet.

use wallpapr_ipc::Settings;

/// The settings Wallpapr runs with and the page's edited copy.
#[derive(Debug, Default)]
pub struct Draft {
    saved: Settings,
    current: Settings,
}

impl Draft {
    pub fn current(&self) -> &Settings {
        &self.current
    }

    #[cfg(test)]
    pub fn saved(&self) -> &Settings {
        &self.saved
    }

    /// Whether anything was edited and not applied.
    pub fn is_dirty(&self) -> bool {
        self.saved != self.current
    }

    pub fn edit(&mut self, change: impl FnOnce(&mut Settings)) {
        change(&mut self.current);
    }

    /// The settings read from Wallpapr. Returns what the controls should
    /// show: the new settings, or `None` while edits are waiting, which
    /// stay as they are.
    pub fn loaded(&mut self, s: Settings) -> Option<Settings> {
        let dirty = self.is_dirty();
        self.saved = s.clone();
        if dirty {
            None
        } else {
            self.current = s.clone();
            Some(s)
        }
    }

    /// `sent` was applied: it is what Wallpapr runs with now.
    pub fn applied(&mut self, sent: Settings) {
        self.saved = sent;
    }

    /// Drops the edits and returns the settings to show again.
    pub fn discard(&mut self) -> Settings {
        self.current = self.saved.clone();
        self.current.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft() -> Draft {
        let mut d = Draft::default();
        d.loaded(Settings::default());
        d
    }

    #[test]
    fn edits_wait_until_applied() {
        let mut d = draft();
        assert!(!d.is_dirty());
        d.edit(|s| s.fps = 60);
        assert!(d.is_dirty());
        assert_eq!(d.current().fps, 60);
        assert_eq!(d.saved().fps, Settings::default().fps);
    }

    #[test]
    fn editing_back_to_the_saved_value_is_not_a_change() {
        let mut d = draft();
        let fps = d.saved().fps;
        d.edit(|s| s.fps = 60);
        d.edit(|s| s.fps = fps);
        assert!(!d.is_dirty());
    }

    #[test]
    fn discard_returns_the_saved_settings() {
        let mut d = draft();
        d.edit(|s| s.particle_speed = 0.2);
        let shown = d.discard();
        assert_eq!(shown, Settings::default());
        assert!(!d.is_dirty());
    }

    #[test]
    fn reloading_keeps_waiting_edits() {
        let mut d = draft();
        d.edit(|s| s.fps = 60);
        let from_service = Settings {
            tray: false,
            ..Settings::default()
        };
        assert_eq!(
            d.loaded(from_service.clone()),
            None,
            "edits must not be overwritten"
        );
        assert_eq!(d.current().fps, 60);
        assert_eq!(d.saved(), &from_service);
    }

    #[test]
    fn reloading_without_edits_shows_the_new_settings() {
        let mut d = draft();
        let from_service = Settings {
            fps: 15,
            ..Settings::default()
        };
        assert_eq!(d.loaded(from_service.clone()), Some(from_service.clone()));
        assert_eq!(d.current(), &from_service);
        assert!(!d.is_dirty());
    }

    #[test]
    fn applying_clears_the_change() {
        let mut d = draft();
        d.edit(|s| s.fps = 60);
        let sent = d.current().clone();
        d.applied(sent);
        assert!(!d.is_dirty());
        assert_eq!(d.saved().fps, 60);
    }

    #[test]
    fn an_edit_made_while_applying_stays_waiting() {
        let mut d = draft();
        d.edit(|s| s.fps = 60);
        let sent = d.current().clone();
        d.edit(|s| s.tray = false);
        d.applied(sent);
        assert!(d.is_dirty(), "the tray edit came after the send");
        assert_eq!(d.saved().fps, 60);
        assert!(!d.current().tray);
    }
}
