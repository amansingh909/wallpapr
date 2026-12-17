//! The main window: a header bar, a sidebar of pages, and a line for
//! problems talking to wallpaprd.

use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;

use crate::about;
use crate::draft::{Unapplied, first_unapplied};
use crate::service;
use crate::settings::SettingsPage;
use crate::wallpapers::{Notify, WallpapersPage};
use crate::winstate::{self, WindowState};

/// Shows the window, or brings the open one forward.
pub fn present(app: &gtk::Application) {
    if let Some(w) = app.active_window() {
        w.present();
        return;
    }
    let state_path = winstate::path();
    let state = state_path
        .as_deref()
        .map(winstate::load)
        .unwrap_or(winstate::DEFAULT);
    let state = winstate::fit(state, &screen_sizes());
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Wallpapr")
        .default_width(state.width)
        .default_height(state.height)
        .build();
    if state.maximized {
        window.maximize();
    }

    let header = gtk::HeaderBar::new();
    let search = gtk::SearchEntry::builder()
        .placeholder_text("Search wallpapers")
        .width_chars(28)
        .build();
    header.set_title_widget(Some(&search));
    let menu = gtk::gio::Menu::new();
    menu.append(Some("Refresh"), Some("win.refresh"));
    menu.append(Some("About Wallpapr"), Some("win.about"));
    let menu_button = gtk::MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .menu_model(&menu)
        .tooltip_text("Menu")
        .build();
    header.pack_end(&menu_button);
    window.set_titlebar(Some(&header));

    let problem = gtk::Label::builder()
        .wrap(true)
        .xalign(0.0)
        .css_classes(["problem"])
        .build();
    let problem_bar = gtk::Revealer::builder().child(&problem).build();
    let notify: Notify = Rc::new(glib::clone!(
        #[weak]
        problem,
        #[weak]
        problem_bar,
        move |m: Option<String>| {
            problem.set_text(m.as_deref().unwrap_or(""));
            problem_bar.set_reveal_child(m.is_some());
        }
    ));
    let wallpapers = Rc::new(WallpapersPage::new(&search, notify.clone()));
    let settings = Rc::new(SettingsPage::new(notify.clone()));

    let stack = gtk::Stack::builder()
        .transition_type(gtk::StackTransitionType::Crossfade)
        .hexpand(true)
        .vexpand(true)
        .build();
    stack.add_titled(&wallpapers.widget, Some("wallpapers"), "Wallpapers");
    stack.add_titled(&settings.widget, Some("settings"), "Settings");
    stack.add_titled(&about::page(), Some("about"), "About");
    let sidebar = gtk::StackSidebar::builder()
        .stack(&stack)
        .width_request(170)
        .build();

    let body = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    body.append(&sidebar);
    body.append(&gtk::Separator::new(gtk::Orientation::Vertical));
    body.append(&stack);
    let outer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    outer.append(&problem_bar);
    outer.append(&body);
    window.set_child(Some(&outer));
    // The search box only searches wallpapers.
    stack.connect_visible_child_name_notify(glib::clone!(
        #[weak]
        search,
        #[strong]
        settings,
        move |stack| {
            let on_wallpapers = stack.visible_child_name().as_deref() == Some("wallpapers");
            search.set_sensitive(on_wallpapers);
            if stack.visible_child_name().as_deref() == Some("settings") {
                settings.refresh();
            }
        }
    ));

    let about = gtk::gio::SimpleAction::new("about", None);
    about.connect_activate(glib::clone!(
        #[weak]
        stack,
        move |_, _| stack.set_visible_child_name("about")
    ));
    window.add_action(&about);
    let refresh = gtk::gio::SimpleAction::new("refresh", None);
    refresh.connect_activate(glib::clone!(
        #[strong]
        wallpapers,
        #[strong]
        settings,
        move |_, _| {
            wallpapers.refresh();
            settings.refresh();
        }
    ));
    window.add_action(&refresh);
    app.set_accels_for_action("win.refresh", &["F5", "<Ctrl>r"]);

    // Set while the "apply your changes?" dialog is up, so a second close
    // request does not open another.
    let asking = Rc::new(std::cell::Cell::new(false));
    window.connect_close_request(glib::clone!(
        #[strong]
        settings,
        #[strong]
        wallpapers,
        move |w| {
            if let Some(p) = &state_path {
                let (width, height) = w.default_size();
                let s = WindowState {
                    width,
                    height,
                    maximized: w.is_maximized(),
                };
                if let Err(e) = winstate::save(p, s) {
                    eprintln!("wallpapr-app: could not save the window size: {e}");
                }
            }
            if settings.applying() {
                // Close once the save on its way is answered; closing again
                // then asks about any edits made meanwhile.
                let weak = w.downgrade();
                settings.when_applied(move |outcome| {
                    if let (true, Some(w)) = (outcome.lets_window_close(), weak.upgrade()) {
                        w.close();
                    }
                });
                return glib::Propagation::Stop;
            }
            if wallpapers.applying() {
                // Same for the wallpaper panel's apply on its way.
                let weak = w.downgrade();
                wallpapers.when_applied(move |outcome| {
                    if let (true, Some(w)) = (outcome.lets_window_close(), weak.upgrade()) {
                        w.close();
                    }
                });
                return glib::Propagation::Stop;
            }
            let Some(which) = first_unapplied(settings.has_changes(), wallpapers.has_changes())
            else {
                return glib::Propagation::Proceed;
            };
            if !asking.replace(true) {
                match which {
                    Unapplied::Settings => ask_about_changes(w, settings.clone(), asking.clone()),
                    Unapplied::Wallpaper => {
                        ask_about_wallpaper(w, wallpapers.clone(), asking.clone())
                    }
                }
            }
            glib::Propagation::Stop
        }
    ));

    window.present();

    // Make sure wallpaprd runs; say so when it cannot be started.
    glib::spawn_future_local(async move {
        let started = gtk::gio::spawn_blocking(service::ensure_running).await;
        match started {
            Ok(Ok(())) => {
                wallpapers.refresh();
                settings.refresh();
            }
            Ok(Err(e)) => notify(Some(format!(
                "Wallpapr's background service is not running: {e}"
            ))),
            Err(_) => notify(Some(
                "Wallpapr's background service could not be checked.".to_string(),
            )),
        }
    });
}

/// Asks what to do with settings edited but not applied when the window
/// closes: keep the window, drop them, or apply them and then close.
fn ask_about_changes(
    window: &gtk::ApplicationWindow,
    settings: Rc<SettingsPage>,
    asking: Rc<std::cell::Cell<bool>>,
) {
    let dialog = gtk::AlertDialog::builder()
        .modal(true)
        .message("Apply your settings changes?")
        .detail("Some settings were changed but not applied yet.")
        .buttons(["Cancel", "Discard", "Apply"])
        .cancel_button(0)
        .default_button(2)
        .build();
    let weak = window.downgrade();
    dialog.choose(Some(window), gtk::gio::Cancellable::NONE, move |choice| {
        asking.set(false);
        let Some(window) = weak.upgrade() else {
            return;
        };
        match choice {
            Ok(1) => {
                settings.discard();
                window.close();
            }
            Ok(2) => {
                let weak = window.downgrade();
                // A failed or partly failed apply keeps the window open
                // with the problem shown.
                settings.apply(move |outcome| {
                    if let (true, Some(w)) = (outcome.lets_window_close(), weak.upgrade()) {
                        w.close();
                    }
                });
            }
            _ => {}
        }
    });
}

/// Asks what to do with the wallpaper panel's edits before closing; closing
/// again afterwards finds nothing left to ask about.
fn ask_about_wallpaper(
    window: &gtk::ApplicationWindow,
    wallpapers: Rc<WallpapersPage>,
    asking: Rc<std::cell::Cell<bool>>,
) {
    let dialog = gtk::AlertDialog::builder()
        .modal(true)
        .message(format!(
            "Apply your changes to {}?",
            wallpapers.edited_title()
        ))
        .detail("Some of this wallpaper's options were changed but not applied yet.")
        .buttons(["Cancel", "Discard", "Apply"])
        .cancel_button(0)
        .default_button(2)
        .build();
    let weak = window.downgrade();
    dialog.choose(Some(window), gtk::gio::Cancellable::NONE, move |choice| {
        asking.set(false);
        let Some(window) = weak.upgrade() else {
            return;
        };
        match choice {
            Ok(1) => {
                wallpapers.discard();
                window.close();
            }
            Ok(2) => {
                let weak = window.downgrade();
                wallpapers.apply(move |outcome| {
                    if let (true, Some(w)) = (outcome.lets_window_close(), weak.upgrade()) {
                        w.close();
                    }
                });
            }
            _ => {}
        }
    });
}

/// Every screen's size in logical pixels, for fitting a saved window size.
fn screen_sizes() -> Vec<(i32, i32)> {
    let Some(display) = gtk::gdk::Display::default() else {
        return Vec::new();
    };
    let monitors = display.monitors();
    (0..monitors.n_items())
        .filter_map(|i| monitors.item(i).and_downcast::<gtk::gdk::Monitor>())
        .map(|m| {
            let g = m.geometry();
            (g.width(), g.height())
        })
        .collect()
}
