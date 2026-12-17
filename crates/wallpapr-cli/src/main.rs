//! `wallpapr`: the command line for wallpaprd.

use std::process::ExitCode;
use std::time::Duration;

use clap::Parser;
use wallpapr_cli::{Cli, to_request};
use wallpapr_ipc::{IpcError, LibraryEntry, Reply, Request, Status, request, socket_path};

fn print_status(s: &Status) {
    println!(
        "GPU {}, {}{}",
        s.gpu,
        s.power,
        if s.paused { ", paused" } else { "" }
    );
    if !s.cover_pause_available {
        println!(
            "(this desktop does not report covering windows, so screens never pause for them)"
        );
    }
    if let Some(e) = &s.config_error {
        println!("config error, using defaults: {e}");
    }
    if let Some(e) = &s.presets_error {
        println!("presets: {e}");
    }
    for sc in &s.screens {
        let title = sc.title.as_deref().unwrap_or("-");
        let fps = if sc.fps > 0.0 {
            format!("  {:.1} fps", sc.fps)
        } else {
            String::new()
        };
        println!(
            "{:<10} {:>4}x{:<4}  {:<28} {}{fps}",
            sc.name, sc.size.0, sc.size.1, title, sc.state
        );
    }
}

fn print_list(entries: &[LibraryEntry]) {
    for e in entries {
        let note = e
            .reason
            .as_deref()
            .map(|r| format!("  ({r})"))
            .unwrap_or_default();
        println!("{:<24} {:<12} {}{note}", e.name, e.kind, e.title);
    }
}

fn show(req: &Request, reply: &Reply) {
    match req {
        Request::Status => match serde_json::from_value::<Status>(reply.data.clone()) {
            Ok(s) => print_status(&s),
            Err(_) => println!("{}", reply.message),
        },
        Request::List => match serde_json::from_value::<Vec<LibraryEntry>>(reply.data.clone()) {
            Ok(l) => print_list(&l),
            Err(_) => println!("{}", reply.message),
        },
        _ => println!("{}", reply.message),
    }
}

fn main() -> ExitCode {
    // Like other command-line tools, end quietly when the reader goes away
    // (`wallpapr list | head`); Rust ignores SIGPIPE by default, which turns
    // a closed pipe into a panic.
    // SAFETY: called first thing in main, before any other thread exists.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    let cli = Cli::parse();
    let cwd = std::env::current_dir().unwrap_or_default();
    let req = to_request(&cli.command, &cwd);
    let sock = match socket_path() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("wallpapr: {e}");
            return ExitCode::from(2);
        }
    };
    // A set can load a large scene first.
    let timeout = Duration::from_secs(60);
    match request(&sock, &req, timeout) {
        Ok(reply) => {
            if cli.json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&reply).unwrap_or_default()
                );
            } else if reply.ok {
                show(&req, &reply);
            } else {
                eprintln!("wallpapr: {}", reply.message);
            }
            if reply.ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err(IpcError::NotRunning) => {
            eprintln!("wallpaprd is not running. Start it with: systemctl --user start wallpaprd");
            ExitCode::from(2)
        }
        Err(e) => {
            eprintln!("wallpapr: {e}");
            ExitCode::from(1)
        }
    }
}
