//! The Settings page: every Wallpapr setting. Changes wait in a bar at
//! the bottom until you apply or discard them.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use gtk::prelude::*;
use gtk::{gio, glib};
use wallpapr_ipc::{Action, BatteryAction, Gpu, Request, Settings, Status};

use crate::draft::{Draft, Outcome};
use crate::service::ask;
use crate::wallpapers::Notify;
use crate::wheel::scroll_page_not_value;

const ACTIONS: [Action; 3] = [Action::Run, Action::Pause, Action::Stop];
const ACTION_NAMES: [&str; 3] = ["Keep running", "Pause", "Stop"];
const BATTERY: [BatteryAction; 4] = [
    BatteryAction::Run,
    BatteryAction::Saver,
    BatteryAction::Pause,
    BatteryAction::Stop,
];
const BATTERY_NAMES: [&str; 4] = ["Keep running", "Battery saver", "Pause", "Stop"];
const WINDOW_INFO_TIP: &str = "Needs a desktop that reports window states, like COSMIC";

pub fn action_index(a: Action) -> u32 {
    ACTIONS.iter().position(|x| *x == a).unwrap_or(0) as u32
}

pub fn index_action(i: u32) -> Action {
    ACTIONS.get(i as usize).copied().unwrap_or(Action::Run)
}

pub fn battery_index(b: BatteryAction) -> u32 {
    BATTERY.iter().position(|x| *x == b).unwrap_or(1) as u32
}

pub fn index_battery(i: u32) -> BatteryAction {
    BATTERY
        .get(i as usize)
        .copied()
        .unwrap_or(BatteryAction::Saver)
}

pub fn fps_choices() -> [u32; 4] {
    [15, 24, 30, 60]
}

pub fn scale_choices() -> [f32; 3] {
    [0.5, 0.75, 1.0]
}

/// Whether a change may be sent: only once the real settings have been
/// shown (so defaults never overwrite them), and not while the code fills
/// the controls.
pub fn may_send(loaded: bool, loading: bool) -> bool {
    loaded && !loading
}

/// The index of the choice nearest `value`.
pub fn nearest(choices: &[f32], value: f32) -> u32 {
    let mut best = 0;
    for (i, c) in choices.iter().enumerate() {
        if (c - value).abs() < (choices[best] - value).abs() {
            best = i;
        }
    }
    best as u32
}

/// Runs once an apply finishes, with how it ended.
type AfterApply = Box<dyn FnOnce(&Outcome)>;

struct Inner {
    /// What Wallpapr runs with and the edits waiting for Apply.
    draft: RefCell<Draft>,
    /// The real settings have been shown at least once.
    loaded: Cell<bool>,
    /// Set while the code fills the controls, so fills are not sent back.
    loading: Cell<bool>,
    page: gtk::Box,
    /// A save is on its way; Apply and Discard wait for it.
    in_flight: Cell<bool>,
    /// Waits for the apply in flight.
    after_apply: RefCell<Vec<AfterApply>>,
    /// The bar with Apply and Discard, shown while edits wait.
    bar: gtk::Revealer,
    /// Apply and Discard, locked while a save is on its way.
    actions: gtk::ActionBar,
    notify: Notify,
    fullscreen: gtk::DropDown,
    maximized: gtk::DropDown,
    covered: gtk::DropDown,
    focused: gtk::DropDown,
    unused: gtk::DropDown,
    window_rows: Vec<gtk::ListBoxRow>,
    covered_row: gtk::ListBoxRow,
    on_battery: gtk::DropDown,
    battery_below: gtk::Scale,
    fps: gtk::DropDown,
    resolution: gtk::DropDown,
    particles: gtk::Switch,
    speed: gtk::Scale,
    size: gtk::Scale,
    login: gtk::Switch,
    tray: gtk::Switch,
    assets: gtk::Label,
    folders: gtk::ListBox,
    gpu: gtk::DropDown,
}

/// The Settings page.
pub struct SettingsPage {
    pub widget: gtk::Widget,
    inner: Rc<Inner>,
}

fn row(title: &str, subtitle: Option<&str>, control: &impl IsA<gtk::Widget>) -> gtk::ListBoxRow {
    let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
    text.set_hexpand(true);
    text.set_valign(gtk::Align::Center);
    text.append(
        &gtk::Label::builder()
            .label(title)
            .xalign(0.0)
            .wrap(true)
            .build(),
    );
    if let Some(sub) = subtitle {
        text.append(
            &gtk::Label::builder()
                .label(sub)
                .xalign(0.0)
                .wrap(true)
                .css_classes(["dim-label", "caption"])
                .build(),
        );
    }
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    b.set_margin_top(10);
    b.set_margin_bottom(10);
    b.set_margin_start(14);
    b.set_margin_end(14);
    b.append(&text);
    control.set_valign(gtk::Align::Center);
    b.append(control);
    gtk::ListBoxRow::builder()
        .child(&b)
        .activatable(false)
        .build()
}

fn group(page: &gtk::Box, title: &str, rows: &[&gtk::ListBoxRow]) -> gtk::ListBox {
    page.append(
        &gtk::Label::builder()
            .label(title)
            .xalign(0.0)
            .css_classes(["heading"])
            .margin_top(18)
            .margin_bottom(6)
            .build(),
    );
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    for r in rows {
        list.append(*r);
    }
    page.append(&list);
    list
}

fn dropdown(names: &[&str]) -> gtk::DropDown {
    gtk::DropDown::from_strings(names)
}

fn slider(lo: f64, hi: f64, step: f64, digits: i32) -> gtk::Scale {
    let s = gtk::Scale::with_range(gtk::Orientation::Horizontal, lo, hi, step);
    s.set_digits(digits);
    s.set_draw_value(true);
    s.set_value_pos(gtk::PositionType::Right);
    s.set_width_request(220);
    scroll_page_not_value(&s);
    s
}

impl SettingsPage {
    pub fn new(notify: Notify) -> SettingsPage {
        let fullscreen = dropdown(&ACTION_NAMES);
        let maximized = dropdown(&ACTION_NAMES);
        let covered = dropdown(&ACTION_NAMES);
        let focused = dropdown(&ACTION_NAMES);
        let unused = dropdown(&ACTION_NAMES);
        let on_battery = dropdown(&BATTERY_NAMES);
        let battery_below = slider(0.0, 100.0, 5.0, 0);
        battery_below.set_format_value_func(|_, v| {
            if v < 0.5 {
                "Off".to_string()
            } else {
                format!("{v:.0}%")
            }
        });
        let fps_names: Vec<String> = fps_choices().iter().map(|f| format!("{f} fps")).collect();
        let fps_refs: Vec<&str> = fps_names.iter().map(String::as_str).collect();
        let fps = dropdown(&fps_refs);
        let resolution = dropdown(&["50%", "75%", "100%"]);
        let particles = gtk::Switch::new();
        let speed = slider(0.05, 4.0, 0.05, 2);
        let size = slider(0.1, 4.0, 0.05, 2);
        let login = gtk::Switch::new();
        let tray = gtk::Switch::new();
        let assets = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .css_classes(["dim-label", "caption"])
            .build();
        let choose_assets = gtk::Button::with_label("Choose");
        let gpu = dropdown(&["Integrated", "Allow NVIDIA"]);

        let page = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .margin_top(12)
            .margin_bottom(24)
            .margin_start(24)
            .margin_end(24)
            .width_request(560)
            .halign(gtk::Align::Center)
            .sensitive(false)
            .build();

        let r_fullscreen = row("A window is fullscreen", None, &fullscreen);
        let r_maximized = row("A window is maximized", None, &maximized);
        let covered_row = row(
            "Windows hide most of the screen",
            Some("95% or more"),
            &covered,
        );
        let r_focused = row("Another app is focused on that screen", None, &focused);
        let r_unused = row(
            "The screen you're not using",
            Some("When the focused window is on another screen"),
            &unused,
        );
        group(
            &page,
            "When something covers a screen",
            &[
                &r_fullscreen,
                &r_maximized,
                &covered_row,
                &r_focused,
                &r_unused,
            ],
        );
        group(
            &page,
            "Battery",
            &[
                &row("On battery", None, &on_battery),
                &row(
                    "Pause below this charge",
                    Some("Off never pauses"),
                    &battery_below,
                ),
            ],
        );
        group(
            &page,
            "Quality",
            &[
                &row("Frame rate limit", None, &fps),
                &row(
                    "Render resolution",
                    Some("Lower is lighter on the GPU"),
                    &resolution,
                ),
                &row(
                    "Particles",
                    Some("Rain, smoke, sparks and the like"),
                    &particles,
                ),
                &row(
                    "Default particle speed",
                    Some("1.00 is each scene's own; a wallpaper can override it"),
                    &speed,
                ),
                &row(
                    "Default particle size",
                    Some("1.00 is each scene's own; a wallpaper can override it"),
                    &size,
                ),
            ],
        );
        let assets_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        assets_box.append(&choose_assets);
        let assets_row = row("Wallpaper Engine assets folder", None, &assets_box);
        if let Some(text) = assets_row.child().and_then(|b| b.first_child())
            && let Some(text) = text.downcast_ref::<gtk::Box>()
        {
            text.append(&assets);
        }
        let folders = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .build();
        group(
            &page,
            "General",
            &[
                &row("Start Wallpapr when you log in", None, &login),
                &row(
                    "Show an icon in the top panel",
                    Some("Pause, open this window or stop Wallpapr from the panel"),
                    &tray,
                ),
                &assets_row,
                &row(
                    "Graphics card",
                    Some("Applies after Wallpapr restarts"),
                    &gpu,
                ),
            ],
        );
        page.append(
            &gtk::Label::builder()
                .label("Wallpaper folders")
                .xalign(0.0)
                .css_classes(["heading"])
                .margin_top(18)
                .margin_bottom(6)
                .build(),
        );
        page.append(&folders);
        let sound = group(
            &page,
            "Sound",
            &[
                &row(
                    "Volume",
                    Some("Comes with scene sound"),
                    &slider(0.0, 100.0, 5.0, 0),
                ),
                &row(
                    "Mute when another app plays sound",
                    None,
                    &gtk::Switch::new(),
                ),
            ],
        );
        sound.set_sensitive(false);

        let scroller = gtk::ScrolledWindow::builder()
            .child(&page)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .build();
        let discard = gtk::Button::with_label("Discard");
        let apply = gtk::Button::builder()
            .label("Apply")
            .css_classes(["suggested-action"])
            .build();
        let actions = gtk::ActionBar::new();
        actions.pack_start(
            &gtk::Label::builder()
                .label("Changes not applied yet")
                .css_classes(["dim-label"])
                .build(),
        );
        actions.pack_end(&apply);
        actions.pack_end(&discard);
        let bar = gtk::Revealer::builder()
            .child(&actions)
            .transition_type(gtk::RevealerTransitionType::SlideUp)
            .build();
        let outer = gtk::Box::new(gtk::Orientation::Vertical, 0);
        outer.append(&scroller);
        outer.append(&bar);

        let inner = Rc::new(Inner {
            draft: RefCell::new(Draft::default()),
            loaded: Cell::new(false),
            loading: Cell::new(false),
            page: page.clone(),
            in_flight: Cell::new(false),
            after_apply: RefCell::new(Vec::new()),
            bar,
            actions: actions.clone(),
            notify,
            fullscreen,
            maximized,
            covered,
            focused,
            unused,
            window_rows: vec![r_fullscreen, r_maximized, r_focused, r_unused],
            covered_row,
            on_battery,
            battery_below,
            fps,
            resolution,
            particles,
            speed,
            size,
            login,
            tray,
            assets,
            folders,
            gpu,
        });
        connect(&inner, &choose_assets);
        let w = Rc::downgrade(&inner);
        apply.connect_clicked(move |_| apply_now(&w, None));
        let w = Rc::downgrade(&inner);
        discard.connect_clicked(move |_| discard_now(&w));
        SettingsPage {
            widget: outer.upcast(),
            inner,
        }
    }

    /// Whether edits are waiting for Apply.
    pub fn has_changes(&self) -> bool {
        self.inner.draft.borrow().is_dirty()
    }

    /// Whether a save is on its way.
    pub fn applying(&self) -> bool {
        self.inner.in_flight.get()
    }

    /// Runs `done` once the save on its way finishes (at once if none is).
    pub fn when_applied(&self, done: impl FnOnce(&Outcome) + 'static) {
        if self.applying() {
            self.inner.after_apply.borrow_mut().push(Box::new(done));
        } else {
            done(&Outcome::Saved);
        }
    }

    /// Applies the waiting edits; `done` learns whether they were saved.
    pub fn apply(&self, done: impl FnOnce(&Outcome) + 'static) {
        apply_now(&Rc::downgrade(&self.inner), Some(Box::new(done)));
    }

    /// Drops the waiting edits.
    pub fn discard(&self) {
        discard_now(&Rc::downgrade(&self.inner));
    }

    /// Reloads the settings and what the desktop reports.
    pub fn refresh(&self) {
        refresh(Rc::downgrade(&self.inner));
    }
}

/// Wires every control to the settings it changes.
fn connect(inner: &Rc<Inner>, choose_assets: &gtk::Button) {
    let w = Rc::downgrade(inner);
    let on_drop = |dd: &gtk::DropDown, w: Weak<Inner>, set: fn(&mut Settings, u32)| {
        dd.connect_selected_notify(move |dd| edit(&w, |s| set(s, dd.selected())));
    };
    on_drop(&inner.fullscreen, w.clone(), |s, i| {
        s.fullscreen = index_action(i)
    });
    on_drop(&inner.maximized, w.clone(), |s, i| {
        s.maximized = index_action(i)
    });
    on_drop(&inner.covered, w.clone(), |s, i| {
        s.covered = index_action(i)
    });
    on_drop(&inner.focused, w.clone(), |s, i| {
        s.focused = index_action(i)
    });
    on_drop(&inner.unused, w.clone(), |s, i| {
        s.unused_screen = index_action(i)
    });
    on_drop(&inner.on_battery, w.clone(), |s, i| {
        s.on_battery = index_battery(i)
    });
    on_drop(&inner.fps, w.clone(), |s, i| {
        s.fps = fps_choices().get(i as usize).copied().unwrap_or(30)
    });
    on_drop(&inner.resolution, w.clone(), |s, i| {
        s.render_scale = scale_choices().get(i as usize).copied().unwrap_or(1.0)
    });
    on_drop(&inner.gpu, w.clone(), |s, i| {
        s.gpu = if i == 1 { Gpu::Nvidia } else { Gpu::Integrated }
    });
    let on_slider = |sc: &gtk::Scale, w: Weak<Inner>, set: fn(&mut Settings, f64)| {
        sc.connect_value_changed(move |sc| edit(&w, |s| set(s, sc.value())));
    };
    on_slider(&inner.battery_below, w.clone(), |s, v| {
        s.battery_below = v.round() as u8
    });
    on_slider(&inner.speed, w.clone(), |s, v| s.particle_speed = v as f32);
    on_slider(&inner.size, w.clone(), |s, v| s.particle_size = v as f32);
    let on_switch = |sw: &gtk::Switch, w: Weak<Inner>, set: fn(&mut Settings, bool)| {
        sw.connect_active_notify(move |sw| edit(&w, |s| set(s, sw.is_active())));
    };
    on_switch(&inner.particles, w.clone(), |s, v| s.particles = v);
    on_switch(&inner.login, w.clone(), |s, v| s.start_at_login = v);
    on_switch(&inner.tray, w.clone(), |s, v| s.tray = v);
    choose_assets.connect_clicked(glib::clone!(
        #[strong]
        w,
        move |b| {
            pick_folder(
                b,
                "Choose the Wallpaper Engine assets folder",
                w.clone(),
                |s, p| s.assets = Some(p),
            )
        }
    ));
}

/// Changes the edited settings; they wait for Apply.
fn edit(weak: &Weak<Inner>, change: impl FnOnce(&mut Settings)) {
    let Some(inner) = weak.upgrade() else {
        return;
    };
    if !may_send(inner.loaded.get(), inner.loading.get()) {
        return;
    }
    inner.draft.borrow_mut().edit(change);
    update_bar(&inner);
}

fn update_bar(inner: &Inner) {
    inner.bar.set_reveal_child(inner.draft.borrow().is_dirty());
    inner.actions.set_sensitive(!inner.in_flight.get());
}

fn apply_now(weak: &Weak<Inner>, done: Option<AfterApply>) {
    let Some(inner) = weak.upgrade() else {
        return;
    };
    if let Some(done) = done {
        inner.after_apply.borrow_mut().push(done);
    }
    // One save at a time; the one on its way answers the waiting callers.
    if inner.in_flight.get() {
        return;
    }
    if !inner.draft.borrow().is_dirty() {
        finish_apply(&inner, &Outcome::Saved);
        return;
    }
    drop(inner);
    send(weak.clone());
}

fn finish_apply(inner: &Inner, outcome: &Outcome) {
    let waiting: Vec<AfterApply> = inner.after_apply.borrow_mut().drain(..).collect();
    for f in waiting {
        f(outcome);
    }
}

fn discard_now(weak: &Weak<Inner>) {
    let Some(inner) = weak.upgrade() else {
        return;
    };
    if inner.in_flight.get() {
        return;
    }
    let shown = inner.draft.borrow_mut().discard();
    show(&inner, &shown, None);
    update_bar(&inner);
}

/// Sends the edited settings. Apply and Discard stay locked until the
/// answer, so only one save is ever on its way.
fn send(weak: Weak<Inner>) {
    let Some(inner) = weak.upgrade() else {
        return;
    };
    inner.in_flight.set(true);
    update_bar(&inner);
    let settings = inner.draft.borrow().current().clone();
    drop(inner);
    glib::spawn_future_local(async move {
        let reply = ask(Request::SetSettings {
            settings: settings.clone(),
        })
        .await;
        let Some(inner) = weak.upgrade() else {
            return;
        };
        inner.in_flight.set(false);
        let outcome = match reply {
            Ok(r) => {
                inner.draft.borrow_mut().applied(settings);
                if r.message == "settings saved" {
                    (inner.notify)(None);
                    Outcome::Saved
                } else {
                    // Saved with a note, like a login change systemd refused.
                    (inner.notify)(Some(r.message.clone()));
                    refresh(weak.clone());
                    Outcome::SavedWithNote(r.message)
                }
            }
            Err(e) => {
                // The edits stay waiting, so nothing is lost.
                let m = format!("Could not save the settings: {e}");
                (inner.notify)(Some(m.clone()));
                Outcome::Failed(m)
            }
        };
        update_bar(&inner);
        finish_apply(&inner, &outcome);
    });
}

fn pick_folder(
    from: &impl IsA<gtk::Widget>,
    title: &str,
    weak: Weak<Inner>,
    set: fn(&mut Settings, PathBuf),
) {
    let dialog = gtk::FileDialog::builder().title(title).modal(true).build();
    let parent = from.root().and_downcast::<gtk::Window>();
    dialog.select_folder(parent.as_ref(), gio::Cancellable::NONE, move |res| {
        let Ok(path) = res.map(|f| f.path()) else {
            return;
        };
        let Some(path) = path else {
            return;
        };
        edit(&weak, |s| set(s, path));
        if let Some(inner) = weak.upgrade() {
            let current = inner.draft.borrow().current().clone();
            show(&inner, &current, None);
        }
    });
}

fn refresh(weak: Weak<Inner>) {
    // A read that started before an apply finished is out of date.
    let Some(started) = weak.upgrade().map(|i| i.draft.borrow().generation()) else {
        return;
    };
    glib::spawn_future_local(async move {
        let settings = ask(Request::Settings).await;
        let status = ask(Request::Status).await;
        let Some(inner) = weak.upgrade() else {
            return;
        };
        match settings.map(|r| serde_json::from_value::<Settings>(r.data)) {
            Ok(Ok(s)) => {
                let status = status
                    .ok()
                    .and_then(|r| serde_json::from_value::<Status>(r.data).ok());
                // Edits waiting for Apply stay on the page.
                let shown = inner.draft.borrow_mut().loaded(s, started);
                match shown {
                    Some(s) => show(&inner, &s, status.as_ref()),
                    None => show_status(&inner, status.as_ref()),
                }
                update_bar(&inner);
                if let Some(e) = status.as_ref().and_then(|st| st.config_error.as_deref()) {
                    (inner.notify)(Some(crate::service::config_problem(e)));
                }
            }
            Ok(Err(e)) => (inner.notify)(Some(format!("Could not read the settings: {e}"))),
            Err(e) => (inner.notify)(Some(format!("Could not read the settings: {e}"))),
        }
    });
}

/// Fills the controls from `s` without sending anything back.
fn show(inner: &Rc<Inner>, s: &Settings, status: Option<&Status>) {
    inner.loading.set(true);
    inner.fullscreen.set_selected(action_index(s.fullscreen));
    inner.maximized.set_selected(action_index(s.maximized));
    inner.covered.set_selected(action_index(s.covered));
    inner.focused.set_selected(action_index(s.focused));
    inner.unused.set_selected(action_index(s.unused_screen));
    inner.on_battery.set_selected(battery_index(s.on_battery));
    inner.battery_below.set_value(s.battery_below as f64);
    let fps: Vec<f32> = fps_choices().iter().map(|&f| f as f32).collect();
    inner.fps.set_selected(nearest(&fps, s.fps as f32));
    inner
        .resolution
        .set_selected(nearest(&scale_choices(), s.render_scale));
    inner.particles.set_active(s.particles);
    inner.speed.set_value(s.particle_speed as f64);
    inner.size.set_value(s.particle_size as f64);
    inner.login.set_active(s.start_at_login);
    inner.tray.set_active(s.tray);
    let home = home_dir();
    inner.assets.set_text(&match &s.assets {
        Some(p) => tilde(p, home.as_deref()),
        None => "Not set: Wallpapr looks in Steam's usual folders".to_string(),
    });
    inner
        .gpu
        .set_selected(if s.gpu == Gpu::Nvidia { 1 } else { 0 });
    fill_folders(inner, &s.library);
    show_status(inner, status);
    inner.loading.set(false);
    inner.loaded.set(true);
    inner.page.set_sensitive(true);
}

/// Greys out the rows the desktop cannot support.
fn show_status(inner: &Inner, status: Option<&Status>) {
    if let Some(st) = status {
        for r in &inner.window_rows {
            r.set_sensitive(st.window_info);
            r.set_tooltip_text((!st.window_info).then_some(WINDOW_INFO_TIP));
        }
        inner.covered_row.set_sensitive(st.cover_pause_available);
        inner
            .covered_row
            .set_tooltip_text((!st.cover_pause_available).then_some(WINDOW_INFO_TIP));
    }
}

fn fill_folders(inner: &Rc<Inner>, folders: &[PathBuf]) {
    inner.folders.remove_all();
    for (i, f) in folders.iter().enumerate() {
        let remove = gtk::Button::builder()
            .icon_name("list-remove-symbolic")
            .tooltip_text("Remove this folder")
            .css_classes(["flat"])
            .build();
        let w = Rc::downgrade(inner);
        remove.connect_clicked(move |_| {
            edit(&w, |s| {
                if i < s.library.len() {
                    s.library.remove(i);
                }
            });
            if let Some(inner) = w.upgrade() {
                let lib = inner.draft.borrow().current().library.clone();
                fill_folders(&inner, &lib);
            }
        });
        inner
            .folders
            .append(&row(&tilde(f, home_dir().as_deref()), None, &remove));
    }
    let add = gtk::Button::with_label("Add folder");
    let w = Rc::downgrade(inner);
    add.connect_clicked(move |b| {
        let w2 = w.clone();
        let dialog = gtk::FileDialog::builder()
            .title("Add a folder of wallpapers")
            .modal(true)
            .build();
        let parent = b.root().and_downcast::<gtk::Window>();
        dialog.select_folder(parent.as_ref(), gio::Cancellable::NONE, move |res| {
            let Some(path) = res.ok().and_then(|f| f.path()) else {
                return;
            };
            edit(&w2, |s| {
                if !s.library.contains(&path) {
                    s.library.push(path.clone());
                }
            });
            if let Some(inner) = w2.upgrade() {
                let lib = inner.draft.borrow().current().library.clone();
                fill_folders(&inner, &lib);
            }
        });
    });
    let hint = if folders.is_empty() {
        "Only ~/.local/share/wallpapr/library for now"
    } else {
        "Wallpapr also looks in ~/.local/share/wallpapr/library"
    };
    inner.folders.append(&row(hint, None, &add));
}

/// The user's home folder, from `HOME`.
fn home_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .map(Into::into)
}

/// A path for showing: the home folder written as `~`.
fn tilde(p: &Path, home: Option<&Path>) -> String {
    match home.and_then(|h| p.strip_prefix(h).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Some(rest) => format!("~/{}", rest.display()),
        None => p.display().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_paths_show_with_a_tilde() {
        let home = Some(Path::new("/home/u"));
        assert_eq!(tilde(Path::new("/home/u/Wallpapers"), home), "~/Wallpapers");
        assert_eq!(tilde(Path::new("/home/u"), home), "~");
        assert_eq!(tilde(Path::new("/home/user2/x"), home), "/home/user2/x");
        assert_eq!(tilde(Path::new("/usr/share/x"), home), "/usr/share/x");
        assert_eq!(tilde(Path::new("/home/u/x"), None), "/home/u/x");
    }

    #[test]
    fn action_index_round_trip() {
        for a in [Action::Run, Action::Pause, Action::Stop] {
            assert_eq!(index_action(action_index(a)), a);
        }
        assert_eq!(action_index(Action::Run), 0);
        assert_eq!(index_action(99), Action::Run);
    }

    #[test]
    fn battery_index_round_trip() {
        for b in [
            BatteryAction::Run,
            BatteryAction::Saver,
            BatteryAction::Pause,
            BatteryAction::Stop,
        ] {
            assert_eq!(index_battery(battery_index(b)), b);
        }
        assert_eq!(index_battery(99), BatteryAction::Saver);
    }

    #[test]
    fn nothing_sent_before_the_real_settings_load() {
        assert!(!may_send(false, false), "not loaded yet");
        assert!(!may_send(true, true), "filling the controls");
        assert!(may_send(true, false));
    }

    #[test]
    fn choices_cover_defaults() {
        let d = Settings::default();
        assert!(fps_choices().contains(&d.fps));
        assert!(scale_choices().contains(&d.render_scale));
        // Values set by hand land on the nearest choice.
        let fps: Vec<f32> = fps_choices().iter().map(|&f| f as f32).collect();
        assert_eq!(nearest(&fps, 20.0), 1);
        assert_eq!(nearest(&fps, 144.0), 3);
        assert_eq!(nearest(&scale_choices(), 0.3), 0);
    }
}
