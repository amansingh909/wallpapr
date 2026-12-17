//! Values edited in the window but not applied yet: the settings, or one
//! wallpaper's own values.

use serde::Serialize;
use serde::de::DeserializeOwned;
use wallpapr_ipc::Settings;

/// How an apply ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Saved,
    /// Saved, with a note about something Wallpapr could not do, like
    /// turning on start at login.
    SavedWithNote(String),
    Failed(String),
}

impl Outcome {
    /// Whether a window waiting on this apply may close: only when
    /// everything was applied, so a note or an error stays in view.
    pub fn lets_window_close(&self) -> bool {
        matches!(self, Outcome::Saved)
    }
}

/// Where edits wait that were not applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unapplied {
    Settings,
    Wallpaper,
}

/// Which edits closing the window asks about first: the settings, then the
/// wallpaper panel.
pub fn first_unapplied(settings: bool, wallpaper: bool) -> Option<Unapplied> {
    if settings {
        Some(Unapplied::Settings)
    } else if wallpaper {
        Some(Unapplied::Wallpaper)
    } else {
        None
    }
}

/// What Wallpapr runs with and the window's edited copy.
#[derive(Debug, Default)]
pub struct Draft<T = Settings> {
    saved: T,
    current: T,
    /// Counts applies, so a read that started before one can be told apart.
    generation: u64,
}

impl<T: Clone + PartialEq + Serialize + DeserializeOwned> Draft<T> {
    /// A draft with nothing edited yet.
    pub fn new(saved: T) -> Draft<T> {
        Draft {
            current: saved.clone(),
            saved,
            generation: 0,
        }
    }

    pub fn current(&self) -> &T {
        &self.current
    }

    #[cfg(test)]
    pub fn saved(&self) -> &T {
        &self.saved
    }

    /// Whether anything was edited and not applied.
    pub fn is_dirty(&self) -> bool {
        self.saved != self.current
    }

    pub fn edit(&mut self, change: impl FnOnce(&mut T)) {
        change(&mut self.current);
    }

    /// Taken when a read of the settings starts; see [`Draft::loaded`].
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// The settings read from Wallpapr by a read that started at
    /// `started` (a [`Draft::generation`]). Returns what the controls
    /// should show: the new settings, or `None` to leave them as they are.
    /// A read that started before an apply finished is out of date and
    /// changes nothing. While edits wait, they stay, and settings changed
    /// elsewhere (a hand edit and `wallpapr reload`) are taken for every
    /// setting not edited here.
    pub fn loaded(&mut self, s: T, started: u64) -> Option<T> {
        if started != self.generation {
            return None;
        }
        if self.is_dirty() {
            self.current = rebase(&self.saved, &self.current, &s);
            self.saved = s;
            None
        } else {
            self.saved = s.clone();
            self.current = s.clone();
            Some(s)
        }
    }

    /// `sent` was applied: it is what Wallpapr runs with now.
    pub fn applied(&mut self, sent: T) {
        self.saved = sent;
        self.generation += 1;
    }

    /// Drops the edits and returns the settings to show again.
    pub fn discard(&mut self) -> T {
        self.current = self.saved.clone();
        self.current.clone()
    }
}

/// `current` moved from `old` onto `new`: every setting not edited here
/// (still equal to `old`) takes its value from `new`.
fn rebase<T: Clone + Serialize + DeserializeOwned>(old: &T, current: &T, new: &T) -> T {
    let (Ok(old), Ok(mut cur), Ok(new)) = (
        serde_json::to_value(old),
        serde_json::to_value(current),
        serde_json::to_value(new),
    ) else {
        return current.clone();
    };
    if let (Some(o), Some(c), Some(n)) = (old.as_object(), cur.as_object_mut(), new.as_object()) {
        for (k, v) in c.iter_mut() {
            if o.get(k) == Some(v)
                && let Some(nv) = n.get(k)
            {
                *v = nv.clone();
            }
        }
    }
    serde_json::from_value(cur).unwrap_or_else(|_| current.clone())
}

#[cfg(test)]
mod tests {

    #[test]
    fn closing_asks_about_settings_first() {
        assert_eq!(first_unapplied(true, true), Some(Unapplied::Settings));
        assert_eq!(first_unapplied(false, true), Some(Unapplied::Wallpaper));
        assert_eq!(first_unapplied(true, false), Some(Unapplied::Settings));
        assert_eq!(first_unapplied(false, false), None);
    }

    #[test]
    fn draft_works_for_wallpaper_values() {
        use wallpapr_ipc::WallpaperValues;
        let mut d = Draft::new(WallpaperValues::default());
        assert!(!d.is_dirty());
        d.edit(|v| {
            v.effect_sizes.insert("Smoke cloud".into(), 2.0);
        });
        assert!(d.is_dirty());
        assert_eq!(d.discard(), WallpaperValues::default());
        assert!(!d.is_dirty());
    }

    use super::*;

    fn draft() -> Draft {
        let mut d = Draft::default();
        d.loaded(Settings::default(), 0);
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
            d.loaded(from_service.clone(), d.generation()),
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
        assert_eq!(
            d.loaded(from_service.clone(), d.generation()),
            Some(from_service.clone())
        );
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

    #[test]
    fn a_read_started_before_an_apply_is_ignored() {
        let mut d = draft();
        let started = d.generation();
        d.edit(|s| s.fps = 60);
        let sent = d.current().clone();
        d.applied(sent);
        // The read began before the apply and carries the old settings.
        assert_eq!(d.loaded(Settings::default(), started), None);
        assert_eq!(d.saved().fps, 60);
        assert_eq!(d.current().fps, 60);
        assert!(!d.is_dirty());
    }

    #[test]
    fn a_reload_while_editing_takes_changes_made_elsewhere() {
        let mut d = draft();
        d.edit(|s| s.fps = 60);
        let elsewhere = Settings {
            tray: false,
            ..Settings::default()
        };
        assert_eq!(d.loaded(elsewhere, d.generation()), None);
        assert_eq!(d.current().fps, 60, "the edit stays");
        assert!(!d.current().tray, "the change made elsewhere is taken");
        assert!(d.is_dirty());
        // Applying now writes only the edit, not the old tray value.
        assert!(!d.current().tray);
    }

    #[test]
    fn only_a_clean_save_closes_the_window() {
        assert!(Outcome::Saved.lets_window_close());
        assert!(!Outcome::SavedWithNote("start at login not changed".into()).lets_window_close());
        assert!(!Outcome::Failed("service not running".into()).lets_window_close());
    }
}
