//! Follows the desktop's light or dark preference (the settings portal's
//! `org.freedesktop.appearance color-scheme`), which plain GTK 4.14 does
//! not read on its own.

use gtk::gio;
use gtk::glib::Variant;
use gtk::prelude::*;

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const SETTINGS: &str = "org.freedesktop.portal.Settings";

/// Whether a `ReadOne` reply (or a `SettingChanged` value) asks for dark.
pub fn dark_from_reply(reply: &Variant) -> Option<bool> {
    let mut v = reply.clone();
    // Unwrap the reply tuple and the variant boxes around the number.
    for _ in 0..3 {
        if let Some(n) = v.get::<u32>() {
            return Some(n == 1);
        }
        v = if v.is_container() && v.n_children() == 1 {
            v.child_value(0)
        } else {
            v.as_variant()?
        };
    }
    v.get::<u32>().map(|n| n == 1)
}

fn apply(dark: bool) {
    if let Some(s) = gtk::Settings::default() {
        s.set_gtk_application_prefer_dark_theme(dark);
    }
}

/// Reads the preference now and follows its changes. Without the portal
/// nothing changes.
pub fn follow() {
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return;
    };
    let reply = bus.call_sync(
        Some(PORTAL),
        PATH,
        SETTINGS,
        "ReadOne",
        Some(&("org.freedesktop.appearance", "color-scheme").to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        1000,
        gio::Cancellable::NONE,
    );
    if let Some(dark) = reply.ok().as_ref().and_then(dark_from_reply) {
        apply(dark);
    }
    #[allow(deprecated)]
    bus.signal_subscribe(
        Some(PORTAL),
        Some(SETTINGS),
        Some("SettingChanged"),
        Some(PATH),
        None,
        gio::DBusSignalFlags::NONE,
        |_, _, _, _, _, params| {
            let (ns, key, value) = match params.get::<(String, String, Variant)>() {
                Some(t) => t,
                None => return,
            };
            if ns == "org.freedesktop.appearance"
                && key == "color-scheme"
                && let Some(dark) = dark_from_reply(&value)
            {
                apply(dark);
            }
        },
    );
    // The session bus connection is shared and lives as long as the app,
    // and the subscription with it.
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_from_portal_reply() {
        // ReadOne answers (v) holding a u32: 0 no preference, 1 dark, 2 light.
        let reply = |n: u32| Variant::tuple_from_iter([Variant::from_variant(&n.to_variant())]);
        assert_eq!(dark_from_reply(&reply(1)), Some(true));
        assert_eq!(dark_from_reply(&reply(2)), Some(false));
        assert_eq!(dark_from_reply(&reply(0)), Some(false));
        assert_eq!(dark_from_reply(&"nonsense".to_variant()), None);
    }
}
