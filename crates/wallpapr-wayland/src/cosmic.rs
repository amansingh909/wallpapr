//! Generated bindings for COSMIC's overlap notification protocol
//! (`protocols/cosmic-overlap-notify-unstable-v1.xml`, from
//! pop-os/cosmic-protocols; see THIRD_PARTY_NOTICES.md).

#![allow(
    clippy::all,
    missing_docs,
    unused_imports,
    non_upper_case_globals,
    non_camel_case_types
)]

pub mod overlap_notify {
    use wayland_client;
    use wayland_client::protocol::*;
    use wayland_protocols::ext::foreign_toplevel_list::v1::client::*;
    use wayland_protocols_wlr::layer_shell::v1::client::*;

    pub mod __interfaces {
        use wayland_client::backend as wayland_backend;
        use wayland_client::protocol::__interfaces::*;
        use wayland_protocols::ext::foreign_toplevel_list::v1::client::__interfaces::*;
        use wayland_protocols_wlr::layer_shell::v1::client::__interfaces::*;
        wayland_scanner::generate_interfaces!("./protocols/cosmic-overlap-notify-unstable-v1.xml");
    }
    use self::__interfaces::*;

    wayland_scanner::generate_client_code!("./protocols/cosmic-overlap-notify-unstable-v1.xml");
}
