//! The main window: a header bar, a sidebar of pages, and a line for
//! problems talking to wallpaprd.

use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;

use crate::service;
use crate::settings::SettingsPage;
use crate::wallpapers::{Notify, WallpapersPage};

/// Shows the window, or brings the open one forward.
pub fn present(app: &gtk::Application) {
    if let Some(w) = app.active_window() {
        w.present();
        return;
    }
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Wallpapr")
        .default_width(1100)
        .default_height(720)
        .build();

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
    stack.add_titled(&about_page(), Some("about"), "About");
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

fn about_page() -> gtk::Widget {
    let page = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .margin_top(48)
        .margin_start(48)
        .margin_end(48)
        .halign(gtk::Align::Center)
        .build();
    let title = gtk::Label::builder()
        .label("Wallpapr")
        .css_classes(["title-1"])
        .build();
    let version = gtk::Label::new(Some(&format!("Version {}", env!("CARGO_PKG_VERSION"))));
    let what = gtk::Label::builder()
        .label(
            "Live wallpapers for the COSMIC desktop. Wallpapr plays Wallpaper Engine \
             scene files you already have; it is not affiliated with Wallpaper Engine \
             or its makers.",
        )
        .wrap(true)
        .max_width_chars(60)
        .justify(gtk::Justification::Center)
        .build();
    let license = gtk::Label::builder()
        .label("Free software under the MIT license.")
        .css_classes(["dim-label"])
        .build();
    page.append(&title);
    page.append(&version);
    page.append(&what);
    page.append(&license);
    page.upcast()
}
