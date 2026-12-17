//! The Wallpapers page: a grid of the library and a details panel.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use gtk::prelude::*;
use gtk::{gdk, glib};
use wallpapr_ipc::{LibraryEntry, Request, Settings, Status, WallpaperValues};

use crate::draft::{Draft, Outcome};
use crate::options::OptionsBox;
use crate::presets::{Actions, Pick, PresetRow, ask_name, confirm, next_name, pick_for};
use crate::service::ask;
use crate::thumbs;

/// Shows a problem in the window (`None` clears it).
pub type Notify = Rc<dyn Fn(Option<String>)>;

/// The details panel's preview size in pixels.
const PREVIEW: u32 = 512;

struct Inner {
    entries: RefCell<Vec<LibraryEntry>>,
    screens: RefCell<Vec<String>>,
    /// The settings' particle speed and size.
    defaults: Cell<(f32, f32)>,
    thumbs: RefCell<HashMap<PathBuf, gdk::Texture>>,
    selected: RefCell<Option<PathBuf>>,
    /// The selected wallpaper's own values: saved, and as edited.
    draft: RefCell<Draft<WallpaperValues>>,
    /// Set while the code puts the grid's selection back.
    reverting: Cell<bool>,
    /// The wallpaper an apply is on its way for.
    applying: RefCell<Option<PathBuf>>,
    /// What waits for that apply to end.
    after_apply: RefCell<Vec<AfterApply>>,
    options: OptionsBox,
    presets: PresetRow,
    notify: Notify,
    grid: gtk::FlowBox,
    search: gtk::SearchEntry,
    empty: gtk::Label,
    details: gtk::Box,
    /// Reset and Apply, kept in view below the scrolling details.
    footer: gtk::Box,
    nothing: gtk::Label,
    preview: gtk::Picture,
    title: gtk::Label,
    kind: gtk::Label,
    playing: gtk::Label,
    reason: gtk::Label,
    targets: gtk::Box,
    apply: gtk::Button,
}

/// The Wallpapers page.
pub struct WallpapersPage {
    pub widget: gtk::Widget,
    inner: Rc<Inner>,
}

fn texture(w: u32, h: u32, px: Vec<u8>) -> gdk::Texture {
    gdk::MemoryTexture::new(
        w as i32,
        h as i32,
        gdk::MemoryFormat::R8g8b8a8,
        &glib::Bytes::from_owned(px),
        (w * 4) as usize,
    )
    .upcast()
}

fn label(text: &str, classes: &[&str]) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .css_classes(classes.to_vec())
        .build()
}

fn kind_text(kind: &str) -> String {
    let mut c = kind.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

impl WallpapersPage {
    pub fn new(search: &gtk::SearchEntry, notify: Notify) -> WallpapersPage {
        let grid = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::Single)
            .activate_on_single_click(true)
            .homogeneous(true)
            .min_children_per_line(2)
            .max_children_per_line(12)
            .row_spacing(12)
            .column_spacing(12)
            .margin_top(16)
            .margin_bottom(16)
            .margin_start(16)
            .margin_end(16)
            .valign(gtk::Align::Start)
            .build();
        let empty = gtk::Label::builder()
            .label(
                "No wallpapers found. Wallpapr looks in ~/.local/share/wallpapr/library \
                 and in the folders you add in Settings.",
            )
            .wrap(true)
            .max_width_chars(50)
            .css_classes(["dim-label"])
            .vexpand(true)
            .visible(false)
            .build();
        let grid_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
        grid_box.append(&grid);
        grid_box.append(&empty);
        let scroller = gtk::ScrolledWindow::builder()
            .child(&grid_box)
            .hexpand(true)
            .vexpand(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build();

        let preview = gtk::Picture::builder()
            .content_fit(gtk::ContentFit::Cover)
            .width_request(288)
            .height_request(288)
            .css_classes(["preview"])
            .overflow(gtk::Overflow::Hidden)
            .build();
        let title = label("", &["title-2"]);
        let kind = label("", &["dim-label"]);
        let playing = label("", &[]);
        let reason = label("", &["warning"]);
        let targets = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .css_classes(["linked"])
            .build();
        let reset = gtk::Button::with_label("Reset");
        reset.set_tooltip_text(Some(
            "Use the creator's options, every effect at its normal size, and the \
             particle speed and size from Settings",
        ));
        let apply = gtk::Button::builder()
            .label("Apply")
            .css_classes(["suggested-action"])
            .build();
        let details = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(10)
            .margin_top(16)
            .margin_bottom(16)
            .margin_start(16)
            .margin_end(16)
            .visible(false)
            .build();
        details.append(&preview);
        details.append(&title);
        details.append(&kind);
        details.append(&playing);
        details.append(&reason);
        details.append(&label("Show on", &["heading"]));
        details.append(&targets);
        let footer = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(8)
            .halign(gtk::Align::End)
            .margin_top(10)
            .margin_bottom(12)
            .margin_start(16)
            .margin_end(16)
            .visible(false)
            .build();
        footer.append(&reset);
        footer.append(&apply);
        let nothing = gtk::Label::builder()
            .label("Pick a wallpaper to see it here.")
            .css_classes(["dim-label"])
            .wrap(true)
            .vexpand(true)
            .build();
        let side = gtk::Box::new(gtk::Orientation::Vertical, 0);
        side.set_width_request(330);
        side.append(&details);
        side.append(&nothing);
        let side_scroller = gtk::ScrolledWindow::builder()
            .child(&side)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .build();
        let side_column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        side_column.append(&side_scroller);
        side_column.append(&footer);

        let page = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        page.append(&scroller);
        page.append(&gtk::Separator::new(gtk::Orientation::Vertical));
        page.append(&side_column);

        let inner = Rc::new_cyclic(|weak: &Weak<Inner>| {
            let w = weak.clone();
            let options = OptionsBox::new(Rc::new(move || {
                if let Some(inner) = w.upgrade() {
                    let values = inner.options.values();
                    inner.draft.borrow_mut().edit(|v| *v = values);
                    show_pick(&inner);
                }
            }));
            let (w1, w2, w3, w4) = (weak.clone(), weak.clone(), weak.clone(), weak.clone());
            let presets = PresetRow::new(Actions {
                pick: Box::new(move |p| preset_picked(&w1, p)),
                save: Box::new(move || save_clicked(w2.clone())),
                rename: Box::new(move || rename_clicked(w3.clone())),
                delete: Box::new(move || delete_clicked(w4.clone())),
            });
            details.append(&presets.widget);
            details.append(&options.widget);
            Inner {
                entries: RefCell::new(Vec::new()),
                screens: RefCell::new(Vec::new()),
                defaults: Cell::new((1.0, 1.0)),
                thumbs: RefCell::new(HashMap::new()),
                selected: RefCell::new(None),
                draft: RefCell::new(Draft::new(WallpaperValues::default())),
                reverting: Cell::new(false),
                applying: RefCell::new(None),
                after_apply: RefCell::new(Vec::new()),
                options,
                presets,
                notify,
                grid,
                search: search.clone(),
                empty,
                details,
                footer,
                nothing,
                preview,
                title,
                kind,
                playing,
                reason,
                targets,
                apply,
            }
        });
        let weak = Rc::downgrade(&inner);
        inner.grid.set_filter_func(glib::clone!(
            #[strong]
            weak,
            move |child| {
                let Some(inner) = weak.upgrade() else {
                    return true;
                };
                let query = inner.search.text();
                inner
                    .entries
                    .borrow()
                    .get(child.index() as usize)
                    .is_none_or(|e| matches(e, &query))
            }
        ));
        search.connect_search_changed(glib::clone!(
            #[strong]
            weak,
            move |_| {
                if let Some(inner) = weak.upgrade() {
                    inner.grid.invalidate_filter();
                }
            }
        ));
        inner.grid.connect_selected_children_changed(glib::clone!(
            #[strong]
            weak,
            move |grid| {
                let Some(inner) = weak.upgrade() else {
                    return;
                };
                if inner.reverting.get() {
                    return;
                }
                let picked = grid.selected_children().first().map(|c| c.index());
                let entry = picked.and_then(|i| inner.entries.borrow().get(i as usize).cloned());
                let Some(e) = entry else {
                    return;
                };
                let editing = inner.selected.borrow().clone();
                match editing {
                    Some(cur)
                        if cur != e.path
                            && asks_before_switch(
                                inner.draft.borrow().is_dirty(),
                                inner.applying.borrow().as_ref() == Some(&cur),
                            ) =>
                    {
                        // Back to the wallpaper being edited, then ask.
                        select_path(&inner, &cur);
                        ask_before_switch(&inner, e.path.clone());
                    }
                    _ => show_details(&inner, &e),
                }
            }
        ));
        reset.connect_clicked(glib::clone!(
            #[strong]
            weak,
            move |_| {
                if let Some(inner) = weak.upgrade()
                    && let Some(e) = selected_entry(&inner)
                {
                    inner
                        .options
                        .show(&e, &WallpaperValues::default(), inner.defaults.get());
                    let values = inner.options.values();
                    inner.draft.borrow_mut().edit(|v| *v = values);
                    show_pick(&inner);
                }
            }
        ));
        inner.apply.connect_clicked(glib::clone!(
            #[strong]
            weak,
            move |_| apply_now(weak.clone(), None, true)
        ));
        WallpapersPage {
            widget: page.upcast(),
            inner,
        }
    }

    /// Reloads the library, the screens and the default options.
    pub fn refresh(&self) {
        refresh(Rc::downgrade(&self.inner));
    }

    /// Whether the panel holds edits not applied yet.
    pub fn has_changes(&self) -> bool {
        self.inner.draft.borrow().is_dirty()
    }

    /// The title of the wallpaper being edited.
    pub fn edited_title(&self) -> String {
        selected_entry(&self.inner).map_or_else(|| "this wallpaper".into(), |e| e.title)
    }

    /// Drops the panel's edits and shows the saved values again.
    pub fn discard(&self) {
        discard_edits(&self.inner);
    }

    /// Saves the panel's edits (without playing the wallpaper anywhere new);
    /// `done` hears how it ended.
    pub fn apply(&self, done: impl FnOnce(&Outcome) + 'static) {
        apply_now(Rc::downgrade(&self.inner), Some(Box::new(done)), false);
    }

    /// Whether an apply is on its way.
    pub fn applying(&self) -> bool {
        self.inner.applying.borrow().is_some()
    }

    /// Runs `done` when the apply on its way ends (at once when none is).
    pub fn when_applied(&self, done: impl FnOnce(&Outcome) + 'static) {
        if self.applying() {
            self.inner.after_apply.borrow_mut().push(Box::new(done));
        } else {
            done(&Outcome::Saved);
        }
    }
}

/// Selects a wallpaper's tile without treating it as the person's pick.
fn select_path(inner: &Inner, path: &Path) {
    let at = inner.entries.borrow().iter().position(|e| e.path == path);
    if let Some(child) = at.and_then(|i| inner.grid.child_at_index(i as i32)) {
        inner.reverting.set(true);
        inner.grid.select_child(&child);
        inner.reverting.set(false);
    }
}

fn discard_edits(inner: &Rc<Inner>) {
    let saved = inner.draft.borrow_mut().discard();
    if let Some(e) = selected_entry(inner) {
        inner.options.show(&e, &saved, inner.defaults.get());
        show_pick(inner);
    }
}

/// Moves to another wallpaper's details once the person said what to do
/// with the edits not applied yet.
fn ask_before_switch(inner: &Rc<Inner>, to: PathBuf) {
    let title = selected_entry(inner).map_or_else(|| "this wallpaper".into(), |e| e.title);
    let dialog = gtk::AlertDialog::builder()
        .modal(true)
        .message(format!("Apply your changes to {title}?"))
        .detail("Some of this wallpaper's options were changed but not applied yet.")
        .buttons(["Cancel", "Discard", "Apply"])
        .cancel_button(0)
        .default_button(2)
        .build();
    let weak = Rc::downgrade(inner);
    let go = move |weak: &Weak<Inner>, to: &Path| {
        if let Some(inner) = weak.upgrade() {
            let entry = inner
                .entries
                .borrow()
                .iter()
                .find(|e| e.path == to)
                .cloned();
            if let Some(e) = entry {
                select_path(&inner, to);
                show_details(&inner, &e);
            }
        }
    };
    dialog.choose(
        window_of(inner).as_ref(),
        gtk::gio::Cancellable::NONE,
        move |choice| match choice {
            Ok(1) => {
                if let Some(inner) = weak.upgrade() {
                    discard_edits(&inner);
                }
                go(&weak, &to);
            }
            Ok(2) => {
                let w = weak.clone();
                apply_now(
                    weak.clone(),
                    Some(Box::new(move |outcome: &Outcome| {
                        if outcome.lets_window_close() {
                            go(&w, &to);
                        }
                    })),
                    false,
                );
            }
            _ => {}
        },
    );
}

fn refresh(weak: Weak<Inner>) {
    glib::spawn_future_local(async move {
        let list = ask(Request::List).await;
        let status = ask(Request::Status).await;
        let settings = ask(Request::Settings).await;
        let Some(inner) = weak.upgrade() else {
            return;
        };
        let entries: Vec<LibraryEntry> = match list {
            Ok(r) => serde_json::from_value(r.data).unwrap_or_default(),
            Err(e) => {
                (inner.notify)(Some(format!("Could not list wallpapers: {e}")));
                return;
            }
        };
        let mut problem = None;
        if let Ok(r) = status
            && let Ok(s) = serde_json::from_value::<Status>(r.data)
        {
            problem = problem_text(s.config_error.as_deref(), s.presets_error.as_deref());
            *inner.screens.borrow_mut() = s.screens.into_iter().map(|s| s.name).collect();
        }
        if let Ok(r) = settings
            && let Ok(s) = serde_json::from_value::<Settings>(r.data)
        {
            inner.defaults.set((s.particle_speed, s.particle_size));
        }
        (inner.notify)(problem);
        fill(&inner, entries);
    });
}

/// Rebuilds the grid; keeps the selection when the wallpaper is still there.
fn fill(inner: &Rc<Inner>, entries: Vec<LibraryEntry>) {
    let keep = inner.selected.borrow().clone();
    inner.grid.remove_all();
    inner.empty.set_visible(entries.is_empty());
    for e in &entries {
        let (tile, picture) = tile(e, inner.thumbs.borrow().get(&e.path));
        inner.grid.insert(&tile, -1);
        if inner.thumbs.borrow().get(&e.path).is_none()
            && let Some(p) = e.preview.clone()
        {
            load_thumb(Rc::downgrade(inner), e.path.clone(), p, picture);
        }
    }
    *inner.entries.borrow_mut() = entries;
    let again = keep.and_then(|k| inner.entries.borrow().iter().position(|e| e.path == k));
    match again.and_then(|i| inner.grid.child_at_index(i as i32)) {
        Some(child) => inner.grid.select_child(&child),
        None => {
            *inner.selected.borrow_mut() = None;
            inner.details.set_visible(false);
            inner.footer.set_visible(false);
            inner.nothing.set_visible(true);
        }
    }
}

/// A tile's thumbnail size on screen, in pixels.
const TILE: i32 = 148;

fn tile(e: &LibraryEntry, thumb: Option<&gdk::Texture>) -> (gtk::Widget, gtk::Image) {
    // An image keeps the size it is given; a picture would ask for the
    // thumbnail's full size and leave room for fewer columns.
    let picture = gtk::Image::builder()
        .pixel_size(TILE)
        .icon_name("image-x-generic-symbolic")
        .css_classes(["thumb"])
        .overflow(gtk::Overflow::Hidden)
        .build();
    if let Some(t) = thumb {
        picture.set_paintable(Some(t));
    }
    let b = gtk::Box::new(gtk::Orientation::Vertical, 4);
    b.add_css_class("tile");
    b.append(&picture);
    let title = gtk::Label::builder()
        .label(&e.title)
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .max_width_chars(16)
        .build();
    b.append(&title);
    let mut sub = kind_text(&e.kind);
    if !e.screens.is_empty() {
        sub.push_str(" · showing");
    }
    b.append(&label(&sub, &["dim-label", "caption"]));
    if !e.playable {
        b.add_css_class("unplayable");
        b.set_tooltip_text(e.reason.as_deref());
    } else {
        b.set_tooltip_text(Some(&e.title));
    }
    (b.upcast(), picture)
}

fn load_thumb(weak: Weak<Inner>, wallpaper: PathBuf, preview: PathBuf, picture: gtk::Image) {
    glib::spawn_future_local(async move {
        let decoded = gtk::gio::spawn_blocking(move || thumbs::load(&preview)).await;
        let Ok(Some((w, h, px))) = decoded else {
            return;
        };
        let tex = texture(w, h, px);
        picture.set_paintable(Some(&tex));
        if let Some(inner) = weak.upgrade() {
            if inner.selected.borrow().as_deref() == Some(wallpaper.as_path())
                && inner.preview.paintable().is_none()
            {
                inner.preview.set_paintable(Some(&tex));
            }
            inner.thumbs.borrow_mut().insert(wallpaper, tex);
        }
    });
}

/// The library entry of the selected wallpaper.
fn selected_entry(inner: &Inner) -> Option<LibraryEntry> {
    let selected = inner.selected.borrow();
    let path = selected.as_ref()?;
    inner
        .entries
        .borrow()
        .iter()
        .find(|e| &e.path == path)
        .cloned()
}

/// What a refresh does to the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshAction {
    /// Show the wallpaper's saved values.
    Replace,
    /// Keep the edits not applied yet; update only the rest.
    KeepEdits,
    /// Show the saved values again but keep the chosen screens.
    KeepTarget,
}

/// A refresh that lands on the wallpaper being edited keeps the edits.
pub fn on_refresh(dirty: bool, same_wallpaper: bool) -> RefreshAction {
    match (dirty, same_wallpaper) {
        (true, true) => RefreshAction::KeepEdits,
        (false, true) => RefreshAction::KeepTarget,
        _ => RefreshAction::Replace,
    }
}

/// Whether an apply's result belongs to the wallpaper now selected.
pub fn apply_lands(selected: Option<&Path>, sent_for: &Path) -> bool {
    selected == Some(sent_for)
}

/// Whether moving to another wallpaper first asks about the edits: not when
/// they are already being applied.
pub fn asks_before_switch(dirty: bool, applying_this: bool) -> bool {
    dirty && !applying_this
}

/// The requests an apply sends: the values, then (`play`) the wallpaper on
/// `screen` (all screens for `None`).
pub fn apply_requests(
    wallpaper: &Path,
    values: &WallpaperValues,
    screen: Option<String>,
    play: bool,
) -> Vec<Request> {
    let mut out = vec![Request::SetOptions {
        wallpaper: wallpaper.to_path_buf(),
        values: values.clone(),
    }];
    if play {
        out.push(Request::Set {
            wallpaper: path_text(wallpaper),
            screen,
        });
    }
    out
}

/// The problems the window shows: the settings file's, then the presets
/// file's.
pub fn problem_text(config_error: Option<&str>, presets_error: Option<&str>) -> Option<String> {
    let parts: Vec<String> = config_error
        .map(crate::service::config_problem)
        .into_iter()
        .chain(presets_error.map(|e| format!("Your presets could not be read: {e}")))
        .collect();
    (!parts.is_empty()).then(|| parts.join(" "))
}

/// Shows which preset the panel's values are.
fn show_pick(inner: &Inner) {
    let Some(e) = selected_entry(inner) else {
        return;
    };
    let pick = pick_for(&e, inner.defaults.get(), inner.draft.borrow().current());
    inner.presets.set(&e.presets, pick);
}

fn preset_picked(weak: &Weak<Inner>, pick: Pick) {
    let Some(inner) = weak.upgrade() else {
        return;
    };
    let Some(e) = selected_entry(&inner) else {
        return;
    };
    let values = match pick {
        Pick::Default => WallpaperValues::default(),
        Pick::Preset(i) => match e.presets.get(i) {
            Some(p) => p.values.clone(),
            None => return,
        },
        Pick::Custom => return,
    };
    inner.options.show(&e, &values, inner.defaults.get());
    let values = inner.options.values();
    inner.draft.borrow_mut().edit(|v| *v = values);
    show_pick(&inner);
}

fn window_of(inner: &Inner) -> Option<gtk::Window> {
    inner.details.root().and_downcast::<gtk::Window>()
}

/// Sends a preset request; refreshes on success (keeping the panel's edits)
/// and shows the problem otherwise.
fn send_preset(weak: Weak<Inner>, req: Request, what: &'static str) {
    glib::spawn_future_local(async move {
        let result = ask(req).await;
        let Some(inner) = weak.upgrade() else {
            return;
        };
        match result {
            Ok(_) => refresh(weak.clone()),
            Err(e) => (inner.notify)(Some(format!("Could not {what}: {e}"))),
        }
    });
}

fn save_clicked(weak: Weak<Inner>) {
    let Some(inner) = weak.upgrade() else {
        return;
    };
    let Some(e) = selected_entry(&inner) else {
        return;
    };
    let initial = inner
        .presets
        .selected_name()
        .unwrap_or_else(|| next_name(&e.presets));
    let parent = window_of(&inner);
    let parent2 = parent.clone();
    ask_name(
        parent.as_ref(),
        "Save preset",
        &initial,
        "Save",
        move |name| {
            let Some(inner) = weak.upgrade() else {
                return;
            };
            let preset = wallpapr_ipc::Preset {
                name: name.clone(),
                values: inner.draft.borrow().current().clone(),
            };
            let req = Request::SavePreset {
                wallpaper: e.path.clone(),
                preset,
            };
            let taken = e
                .presets
                .iter()
                .any(|p| p.name.to_lowercase() == name.to_lowercase());
            let w = weak.clone();
            if taken {
                confirm(
                    parent2.as_ref(),
                    &format!("Replace the preset {name}?"),
                    "Replace",
                    move || send_preset(w, req, "save the preset"),
                );
            } else {
                send_preset(w, req, "save the preset");
            }
        },
    );
}

fn rename_clicked(weak: Weak<Inner>) {
    let Some(inner) = weak.upgrade() else {
        return;
    };
    let (Some(e), Some(from)) = (selected_entry(&inner), inner.presets.selected_name()) else {
        return;
    };
    let parent = window_of(&inner);
    let initial = from.clone();
    ask_name(
        parent.as_ref(),
        "Rename preset",
        &initial,
        "Rename",
        move |to| {
            send_preset(
                weak.clone(),
                Request::RenamePreset {
                    wallpaper: e.path.clone(),
                    from: from.clone(),
                    to,
                },
                "rename the preset",
            );
        },
    );
}

fn delete_clicked(weak: Weak<Inner>) {
    let Some(inner) = weak.upgrade() else {
        return;
    };
    let (Some(e), Some(name)) = (selected_entry(&inner), inner.presets.selected_name()) else {
        return;
    };
    let parent = window_of(&inner);
    confirm(
        parent.as_ref(),
        &format!("Delete the preset {name}?"),
        "Delete",
        move || {
            send_preset(
                weak,
                Request::DeletePreset {
                    wallpaper: e.path.clone(),
                    name,
                },
                "delete the preset",
            )
        },
    );
}

fn show_details(inner: &Rc<Inner>, e: &LibraryEntry) {
    let same = inner.selected.borrow().as_deref() == Some(e.path.as_path());
    let action = on_refresh(inner.draft.borrow().is_dirty(), same);
    *inner.selected.borrow_mut() = Some(e.path.clone());
    inner.nothing.set_visible(false);
    inner.details.set_visible(true);
    inner.footer.set_visible(true);
    inner.title.set_text(&e.title);
    inner.kind.set_text(&kind_text(&e.kind));
    inner.playing.set_text(&if e.screens.is_empty() {
        "Not showing now".to_string()
    } else {
        format!("Showing on {}", e.screens.join(", "))
    });
    inner.reason.set_text(e.reason.as_deref().unwrap_or(""));
    inner.reason.set_visible(!e.playable);
    inner.apply.set_sensitive(e.playable);
    inner
        .preview
        .set_paintable(inner.thumbs.borrow().get(&e.path));
    if let Some(p) = e.preview.clone() {
        load_preview(Rc::downgrade(inner), e.path.clone(), p);
    }
    inner.options.widget.set_visible(e.playable);
    inner.presets.widget.set_visible(e.playable);
    if action == RefreshAction::KeepEdits {
        show_pick(inner);
        return;
    }
    if action == RefreshAction::KeepTarget {
        inner.options.show(e, &e.own, inner.defaults.get());
        *inner.draft.borrow_mut() = Draft::new(inner.options.values());
        show_pick(inner);
        return;
    }
    while let Some(c) = inner.targets.first_child() {
        inner.targets.remove(&c);
    }
    let all = gtk::ToggleButton::with_label("All screens");
    all.set_active(true);
    inner.targets.append(&all);
    for name in inner.screens.borrow().iter() {
        let b = gtk::ToggleButton::with_label(name);
        b.set_group(Some(&all));
        inner.targets.append(&b);
    }
    inner.options.show(e, &e.own, inner.defaults.get());
    // The saved values as the controls hold them, so nothing reads as edited.
    *inner.draft.borrow_mut() = Draft::new(inner.options.values());
    show_pick(inner);
}

fn load_preview(weak: Weak<Inner>, wallpaper: PathBuf, preview: PathBuf) {
    glib::spawn_future_local(async move {
        let decoded = gtk::gio::spawn_blocking(move || thumbs::load_sized(&preview, PREVIEW)).await;
        let Ok(Some((w, h, px))) = decoded else {
            return;
        };
        if let Some(inner) = weak.upgrade()
            && inner.selected.borrow().as_deref() == Some(wallpaper.as_path())
        {
            inner.preview.set_paintable(Some(&texture(w, h, px)));
        }
    });
}

/// The screen the "Show on" buttons pick; `None` for all screens.
fn target(inner: &Inner) -> Option<String> {
    let mut child = inner.targets.first_child();
    let mut first = true;
    while let Some(c) = child {
        if let Some(b) = c.downcast_ref::<gtk::ToggleButton>()
            && b.is_active()
        {
            return if first {
                None
            } else {
                b.label().map(|l| l.to_string())
            };
        }
        first = false;
        child = c.next_sibling();
    }
    None
}

/// What runs when an apply started from a question ends.
type AfterApply = Box<dyn FnOnce(&Outcome)>;

/// Applies the panel's values: saves them, and with `play` also shows the
/// wallpaper on the chosen screens. The result lands only on the wallpaper
/// it was sent for, even if another one is selected by then.
fn apply_now(weak: Weak<Inner>, done: Option<AfterApply>, play: bool) {
    let Some(inner) = weak.upgrade() else {
        return;
    };
    let Some(wallpaper) = inner.selected.borrow().clone() else {
        if let Some(done) = done {
            done(&Outcome::Saved);
        }
        return;
    };
    let values = inner.draft.borrow().current().clone();
    let requests = apply_requests(&wallpaper, &values, target(&inner), play);
    inner.apply.set_sensitive(false);
    *inner.applying.borrow_mut() = Some(wallpaper.clone());
    drop(inner);
    glib::spawn_future_local(async move {
        let mut result = Ok(());
        for req in requests {
            if let Err(e) = ask(req).await {
                result = Err(e);
                break;
            }
        }
        let Some(inner) = weak.upgrade() else {
            return;
        };
        inner.apply.set_sensitive(true);
        *inner.applying.borrow_mut() = None;
        let outcome = match result {
            Ok(()) => {
                if apply_lands(inner.selected.borrow().as_deref(), &wallpaper) {
                    inner.draft.borrow_mut().applied(values);
                }
                refresh(weak.clone());
                Outcome::Saved
            }
            Err(e) => {
                let msg = format!("Could not apply the wallpaper: {e}");
                (inner.notify)(Some(msg.clone()));
                Outcome::Failed(msg)
            }
        };
        let waiting: Vec<AfterApply> = inner.after_apply.borrow_mut().drain(..).collect();
        drop(inner);
        if let Some(done) = done {
            done(&outcome);
        }
        for w in waiting {
            w(&outcome);
        }
    });
}

fn path_text(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// Whether a wallpaper's title or folder name contains the search text,
/// ignoring case. Empty text matches everything.
pub fn matches(entry: &LibraryEntry, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    q.is_empty()
        || entry.title.to_lowercase().contains(&q)
        || entry.name.to_lowercase().contains(&q)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refresh_keeps_edits_on_the_same_wallpaper() {
        assert_eq!(on_refresh(true, true), RefreshAction::KeepEdits);
        assert_eq!(on_refresh(false, true), RefreshAction::KeepTarget);
        assert_eq!(on_refresh(true, false), RefreshAction::Replace);
        assert_eq!(on_refresh(false, false), RefreshAction::Replace);
    }

    #[test]
    fn apply_result_only_lands_on_its_wallpaper() {
        let x = Path::new("/lib/x");
        assert!(apply_lands(Some(x), x));
        assert!(!apply_lands(Some(Path::new("/lib/y")), x));
        assert!(!apply_lands(None, x));
    }

    #[test]
    fn switching_during_an_apply_does_not_ask() {
        assert!(asks_before_switch(true, false));
        assert!(
            !asks_before_switch(true, true),
            "the edits are on their way"
        );
        assert!(!asks_before_switch(false, false));
    }

    #[test]
    fn apply_from_a_question_only_saves_options() {
        let v = WallpaperValues::default();
        let w = Path::new("/lib/x");
        let play = apply_requests(w, &v, Some("eDP-1".into()), true);
        assert_eq!(play.len(), 2);
        assert!(matches!(&play[1], Request::Set { screen: Some(s), .. } if s == "eDP-1"));
        let save = apply_requests(w, &v, None, false);
        assert_eq!(save.len(), 1);
        assert!(matches!(&save[0], Request::SetOptions { .. }));
    }

    #[test]
    fn problems_show_config_then_presets() {
        assert_eq!(problem_text(None, None), None);
        let p = problem_text(None, Some("presets.json could not be read")).unwrap();
        assert!(p.contains("presets.json could not be read"), "{p}");
        let both = problem_text(Some("bad toml"), Some("bad presets")).unwrap();
        assert!(
            both.contains("bad toml") && both.contains("bad presets"),
            "{both}"
        );
    }
    use std::path::PathBuf;

    fn entry(name: &str, title: &str) -> LibraryEntry {
        LibraryEntry {
            path: PathBuf::from(format!("/w/{name}")),
            name: name.into(),
            title: title.into(),
            kind: "scene".into(),
            playable: true,
            reason: None,
            preview: None,
            screens: Vec::new(),
            own: Default::default(),
            options: Vec::new(),
            effects: Vec::new(),
            presets: Vec::new(),
        }
    }

    #[test]
    fn search_matches_title_and_folder() {
        let e = entry("2055397595", "Nissan GT-R35");
        assert!(matches(&e, ""));
        assert!(matches(&e, "  "));
        assert!(matches(&e, "gt-r"));
        assert!(matches(&e, "NISSAN"));
        assert!(matches(&e, "20553"));
        assert!(!matches(&e, "itachi"));
    }
}
