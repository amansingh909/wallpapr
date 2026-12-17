//! The panel's preset row: pick, save, rename and delete a wallpaper's
//! named presets.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use wallpapr_ipc::{LibraryEntry, Preset, WallpaperValues};

/// What the preset list shows for the panel's values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    /// The creator's values.
    Default,
    /// The preset at this index.
    Preset(usize),
    /// Values no preset holds.
    Custom,
}

/// The preset whose values these are (the first one), else the creator's
/// values when nothing is changed, else custom.
pub fn matching(presets: &[Preset], values: &WallpaperValues) -> Pick {
    if let Some(i) = presets.iter().position(|p| &p.values == values) {
        Pick::Preset(i)
    } else if values.is_default() {
        Pick::Default
    } else {
        Pick::Custom
    }
}

/// What the list shows for the panel's `current` values on `entry`, with
/// each preset read the way the panel would hold it (see
/// [`crate::options::normalize`]), so a preset whose wallpaper lost an
/// option, or whose speed now equals the settings, still matches.
pub fn pick_for(entry: &LibraryEntry, defaults: (f32, f32), current: &WallpaperValues) -> Pick {
    let held: Vec<Preset> = entry
        .presets
        .iter()
        .map(|p| Preset {
            name: p.name.clone(),
            values: crate::options::normalize(entry, defaults, &p.values),
        })
        .collect();
    matching(&held, current)
}

/// "Preset 1", "Preset 2" ...: the first one no preset uses, letter case
/// ignored.
pub fn next_name(presets: &[Preset]) -> String {
    (1..)
        .map(|n| format!("Preset {n}"))
        .find(|name| {
            !presets
                .iter()
                .any(|p| p.name.to_lowercase() == name.to_lowercase())
        })
        .unwrap_or_default()
}

/// What the row asks the page to do.
pub struct Actions {
    pub pick: Box<dyn Fn(Pick)>,
    pub save: Box<dyn Fn()>,
    pub rename: Box<dyn Fn()>,
    pub delete: Box<dyn Fn()>,
}

/// The preset list with its Save… button and Rename…/Delete menu.
pub struct PresetRow {
    pub widget: gtk::Widget,
    dropdown: gtk::DropDown,
    model: gtk::StringList,
    rename: gtk::Button,
    delete: gtk::Button,
    /// Set while the code fills the list, so it is not taken as a pick.
    filling: Rc<Cell<bool>>,
    /// The preset names in the list, after "Creator's default".
    names: Rc<RefCell<Vec<String>>>,
}

impl PresetRow {
    pub fn new(actions: Actions) -> PresetRow {
        let model = gtk::StringList::new(&["Creator's default"]);
        let dropdown = gtk::DropDown::builder()
            .model(&model)
            .hexpand(true)
            .tooltip_text("Pick a preset to fill the controls; Apply plays it")
            .build();
        let save = gtk::Button::with_label("Save…");
        save.set_tooltip_text(Some("Save the controls' values as a preset"));
        let rename = gtk::Button::builder()
            .label("Rename…")
            .css_classes(["flat"])
            .build();
        let delete = gtk::Button::builder()
            .label("Delete")
            .css_classes(["flat", "destructive-action"])
            .build();
        let menu_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        menu_box.append(&rename);
        menu_box.append(&delete);
        let popover = gtk::Popover::builder().child(&menu_box).build();
        let menu = gtk::MenuButton::builder()
            .icon_name("view-more-symbolic")
            .popover(&popover)
            .tooltip_text("More preset actions")
            .build();
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        row.append(&dropdown);
        row.append(&save);
        row.append(&menu);
        let filling = Rc::new(Cell::new(false));
        let names: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
        let Actions {
            pick,
            save: on_save,
            rename: on_rename,
            delete: on_delete,
        } = actions;
        dropdown.connect_selected_notify(glib::clone!(
            #[strong]
            filling,
            #[strong]
            names,
            move |d| {
                if filling.get() {
                    return;
                }
                let i = d.selected() as usize;
                let count = names.borrow().len();
                let p = match i {
                    0 => Pick::Default,
                    i if i <= count => Pick::Preset(i - 1),
                    _ => Pick::Custom,
                };
                pick(p);
            }
        ));
        save.connect_clicked(move |_| on_save());
        rename.connect_clicked(glib::clone!(
            #[strong]
            popover,
            move |_| {
                popover.popdown();
                on_rename();
            }
        ));
        delete.connect_clicked(glib::clone!(
            #[strong]
            popover,
            move |_| {
                popover.popdown();
                on_delete();
            }
        ));
        let box_ = gtk::Box::new(gtk::Orientation::Vertical, 4);
        box_.append(
            &gtk::Label::builder()
                .label("Preset")
                .xalign(0.0)
                .css_classes(["heading"])
                .build(),
        );
        box_.append(&row);
        PresetRow {
            widget: box_.upcast(),
            dropdown,
            model,
            rename,
            delete,
            filling,
            names,
        }
    }

    /// Lists `presets` and selects `pick`; "Custom" is listed only while it
    /// is the pick.
    pub fn set(&self, presets: &[Preset], pick: Pick) {
        self.filling.set(true);
        let mut items: Vec<String> = vec!["Creator's default".into()];
        items.extend(presets.iter().map(|p| p.name.clone()));
        if pick == Pick::Custom {
            items.push("Custom".into());
        }
        let refs: Vec<&str> = items.iter().map(String::as_str).collect();
        self.model.splice(0, self.model.n_items(), &refs);
        *self.names.borrow_mut() = presets.iter().map(|p| p.name.clone()).collect();
        let at = match pick {
            Pick::Default => 0,
            Pick::Preset(i) => i + 1,
            Pick::Custom => presets.len() + 1,
        };
        self.dropdown.set_selected(at as u32);
        let on_preset = matches!(pick, Pick::Preset(_));
        self.rename.set_sensitive(on_preset);
        self.delete.set_sensitive(on_preset);
        self.filling.set(false);
    }

    /// The selected preset's name, when a preset is selected.
    pub fn selected_name(&self) -> Option<String> {
        let i = self.dropdown.selected() as usize;
        (i >= 1)
            .then(|| self.names.borrow().get(i - 1).cloned())
            .flatten()
    }
}

/// Asks for a preset name in a small window over `parent`; `done` gets the
/// name when the person confirms.
pub fn ask_name(
    parent: Option<&gtk::Window>,
    title: &str,
    initial: &str,
    confirm: &str,
    done: impl Fn(String) + 'static,
) {
    let window = gtk::Window::builder()
        .title(title)
        .modal(true)
        .resizable(false)
        .default_width(340)
        .build();
    window.set_transient_for(parent);
    let entry = gtk::Entry::builder()
        .text(initial)
        .max_length(64)
        .activates_default(true)
        .build();
    let cancel = gtk::Button::with_label("Cancel");
    let ok = gtk::Button::builder()
        .label(confirm)
        .css_classes(["suggested-action"])
        .build();
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    buttons.append(&cancel);
    buttons.append(&ok);
    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(16)
        .margin_bottom(16)
        .margin_start(16)
        .margin_end(16)
        .build();
    body.append(&gtk::Label::builder().label("Name").xalign(0.0).build());
    body.append(&entry);
    body.append(&buttons);
    window.set_child(Some(&body));
    window.set_default_widget(Some(&ok));
    let sync = glib::clone!(
        #[strong]
        ok,
        move |e: &gtk::Entry| ok.set_sensitive(!e.text().trim().is_empty())
    );
    sync(&entry);
    entry.connect_changed(sync);
    cancel.connect_clicked(glib::clone!(
        #[weak]
        window,
        move |_| window.close()
    ));
    ok.connect_clicked(glib::clone!(
        #[weak]
        window,
        #[weak]
        entry,
        move |_| {
            let name = entry.text().trim().to_string();
            if !name.is_empty() {
                window.close();
                done(name);
            }
        }
    ));
    window.present();
    entry.grab_focus();
    entry.select_region(0, -1);
}

/// Asks a yes or no question over `parent`; `yes` runs on the second button.
pub fn confirm(
    parent: Option<&gtk::Window>,
    message: &str,
    yes_label: &str,
    yes: impl FnOnce() + 'static,
) {
    let dialog = gtk::AlertDialog::builder()
        .message(message)
        .buttons(["Cancel", yes_label])
        .cancel_button(0)
        .default_button(1)
        .modal(true)
        .build();
    dialog.choose(parent, gtk::gio::Cancellable::NONE, move |r| {
        if r == Ok(1) {
            yes();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preset(name: &str, values: WallpaperValues) -> Preset {
        Preset {
            name: name.into(),
            values,
        }
    }

    #[test]
    fn matching_finds_preset_default_and_custom() {
        let night = WallpaperValues {
            particle_speed: Some(0.2),
            ..Default::default()
        };
        let presets = vec![
            preset("Night", night.clone()),
            preset("Plain", WallpaperValues::default()),
        ];
        assert_eq!(matching(&presets, &night), Pick::Preset(0));
        assert_eq!(
            matching(&presets, &WallpaperValues::default()),
            Pick::Preset(1),
            "a preset wins"
        );
        assert_eq!(
            matching(&presets[..1], &WallpaperValues::default()),
            Pick::Default
        );
        let other = WallpaperValues {
            particle_size: Some(2.0),
            ..Default::default()
        };
        assert_eq!(matching(&presets, &other), Pick::Custom);
    }

    #[test]
    fn presets_match_after_options_vanish_or_defaults_move() {
        use wallpapr_ipc::{LibraryEntry, OptionInfo, OptionKind};
        let snow = OptionInfo {
            key: "snow".into(),
            kind: OptionKind::Switch,
            label: "Snow".into(),
            default: serde_json::json!(true),
            min: None,
            max: None,
            step: None,
            choices: Vec::new(),
            condition: None,
            shown: true,
        };
        let entry = LibraryEntry {
            path: "/w".into(),
            name: "w".into(),
            title: "W".into(),
            kind: "scene".into(),
            playable: true,
            reason: None,
            preview: None,
            screens: Vec::new(),
            own: WallpaperValues::default(),
            options: vec![snow],
            effects: Vec::new(),
            presets: vec![
                preset(
                    "Night",
                    WallpaperValues {
                        options: [
                            ("snow".to_string(), serde_json::json!(false)),
                            ("rain".to_string(), serde_json::json!(true)),
                        ]
                        .into(),
                        ..Default::default()
                    },
                ),
                preset(
                    "Fast",
                    WallpaperValues {
                        particle_speed: Some(2.0),
                        ..Default::default()
                    },
                ),
            ],
        };
        // What the panel reads back after picking "Night": the gone option
        // "rain" is not there.
        let night = WallpaperValues {
            options: [("snow".to_string(), serde_json::json!(false))].into(),
            ..Default::default()
        };
        assert_eq!(pick_for(&entry, (1.0, 1.0), &night), Pick::Preset(0));
        // The settings' default speed became 2.0, so "Fast" reads back as
        // nothing changed.
        assert_eq!(
            pick_for(&entry, (2.0, 1.0), &WallpaperValues::default()),
            Pick::Preset(1)
        );
    }

    #[test]
    fn next_name_skips_used_names() {
        assert_eq!(next_name(&[]), "Preset 1");
        let used = vec![
            preset("Preset 1", WallpaperValues::default()),
            preset("preset 2", WallpaperValues::default()),
        ];
        assert_eq!(next_name(&used), "Preset 3");
    }
}
