//! `wallpapr-app`: the Wallpapr window. It only talks to wallpaprd, which
//! draws the wallpapers and keeps running when the window closes.

mod about;
#[allow(dead_code)] // Used by the options panel (next commit).
mod condition;
mod draft;
mod scheme;
mod service;
mod settings;
mod thumbs;
mod wallpapers;
mod wheel;
mod window;
mod winstate;

use gtk::prelude::*;

pub const APP_ID: &str = wallpapr_ipc::APP_ID;

fn main() -> gtk::glib::ExitCode {
    if std::env::args()
        .skip(1)
        .any(|a| a == "--version" || a == "-V")
    {
        println!("wallpapr-app {}", env!("CARGO_PKG_VERSION"));
        return gtk::glib::ExitCode::SUCCESS;
    }
    let app = gtk::Application::builder().application_id(APP_ID).build();
    app.connect_startup(|_| {
        gtk::Window::set_default_icon_name(APP_ID);
        scheme::follow();
        let css = gtk::CssProvider::new();
        css.load_from_string(include_str!("style.css"));
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &css,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
    });
    app.connect_activate(window::present);
    app.run()
}
