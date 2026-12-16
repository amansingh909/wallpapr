//! The About page: what Wallpapr is, who made it, its license, and credits.

use gtk::glib;
use gtk::prelude::*;

/// One project Wallpapr owes something to.
pub struct Credit {
    pub name: &'static str,
    pub url: &'static str,
    pub note: &'static str,
}

/// Every project in THIRD_PARTY_NOTICES.md, then the ones Wallpapr learned
/// from or is built on.
pub const CREDITS: &[Credit] = &[
    Credit {
        name: "kabe",
        url: "https://github.com/KawaseDev/kabe",
        note: "by KawaseDev (MIT): the Wallpaper Engine file readers and the particle simulator",
    },
    Credit {
        name: "anima",
        url: "https://github.com/AkerimC/anima",
        note: "by AkerimC (MIT): shader translation, effects and scene layout",
    },
    Credit {
        name: "wallpaper-hub",
        url: "https://github.com/Sunrise-Valley/wallpaper-hub",
        note: "by Sunrise-Valley (MIT): a guide to working with COSMIC",
    },
    Credit {
        name: "COSMIC protocols",
        url: "https://github.com/pop-os/cosmic-protocols",
        note: "by System76 and contributors: the window and overlap reports Wallpapr reads",
    },
    Credit {
        name: "linux-wallpaperengine",
        url: "https://github.com/Almamu/linux-wallpaperengine",
        note: "by Almamu: years of work on how scenes play, studied for ideas (no code taken)",
    },
    Credit {
        name: "GTK and gtk-rs",
        url: "https://gtk-rs.org",
        note: "the toolkit this window is built with",
    },
    Credit {
        name: "Smithay client toolkit",
        url: "https://github.com/Smithay/client-toolkit",
        note: "Wayland surfaces behind the desktop",
    },
];

pub const AUTHOR: &str = "Aman Singh";
pub const AUTHOR_URL: &str = "https://github.com/amansingh909";

/// "Made by" with the maker's GitHub page as a link.
fn author_markup() -> String {
    let shown = AUTHOR_URL.trim_start_matches("https://");
    format!(
        "Made by {} · <a href=\"{}\">{}</a>",
        escape(AUTHOR),
        escape(AUTHOR_URL),
        escape(shown)
    )
}

fn escape(s: &str) -> String {
    glib::markup_escape_text(s).to_string()
}

pub fn page() -> gtk::Widget {
    let page = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .margin_top(40)
        .margin_bottom(32)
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
    let author = gtk::Label::builder()
        .use_markup(true)
        .label(author_markup())
        .build();
    page.append(&title);
    page.append(&version);
    page.append(&author);
    page.append(&what);
    page.append(&license);
    page.append(
        &gtk::Label::builder()
            .label("Credits")
            .css_classes(["heading"])
            .margin_top(18)
            .build(),
    );
    let list = gtk::Box::new(gtk::Orientation::Vertical, 8);
    for c in CREDITS {
        let line = gtk::Label::builder()
            .use_markup(true)
            .label(format!(
                "<a href=\"{}\">{}</a> {}",
                escape(c.url),
                escape(c.name),
                escape(c.note)
            ))
            .wrap(true)
            .max_width_chars(60)
            .xalign(0.0)
            .build();
        list.append(&line);
    }
    page.append(&list);
    page.append(
        &gtk::Label::builder()
            .label("The full license notices are in THIRD_PARTY_NOTICES.md.")
            .css_classes(["dim-label", "caption"])
            .margin_top(8)
            .build(),
    );
    gtk::ScrolledWindow::builder()
        .child(&page)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build()
        .upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn author_line_names_the_maker_and_links_to_github() {
        let m = author_markup();
        assert!(m.starts_with("Made by Aman Singh"), "{m}");
        assert!(
            m.contains("<a href=\"https://github.com/amansingh909\">github.com/amansingh909</a>"),
            "{m}"
        );
    }

    #[test]
    fn credits_cover_the_notices() {
        let notices = include_str!("../../../THIRD_PARTY_NOTICES.md");
        for heading in notices.lines().filter_map(|l| l.strip_prefix("## ")) {
            assert!(
                CREDITS.iter().any(|c| c.name == heading.trim()),
                "About has no credit for {heading}"
            );
        }
        for c in CREDITS {
            assert!(c.url.starts_with("https://"), "{}", c.name);
            assert!(!c.note.is_empty(), "{}", c.name);
        }
    }
}
