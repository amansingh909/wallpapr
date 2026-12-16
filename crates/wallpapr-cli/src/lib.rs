//! Turning `wallpapr` command lines into requests for `wallpaprd`.

use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand};
use wallpapr_ipc::Request;

/// Controls wallpaprd, the Wallpapr service.
#[derive(Debug, Parser)]
#[command(name = "wallpapr", version)]
pub struct Cli {
    /// Print the service's raw JSON reply.
    #[arg(long, global = true)]
    pub json: bool,
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Show the screens and what they are playing.
    Status,
    /// Play a wallpaper: a folder, or a folder name or title from the library.
    Set {
        wallpaper: String,
        /// Only on this screen (default: every screen).
        #[arg(long)]
        screen: Option<String>,
    },
    /// Stop showing wallpapers; COSMIC's own background shows again.
    Clear {
        #[arg(long)]
        screen: Option<String>,
    },
    /// Pause every screen.
    Pause,
    /// Resume after pause.
    Resume,
    /// Reread the config file.
    Reload,
    /// List the wallpapers in the library.
    List,
    /// Save what a screen shows to a PNG file.
    Snapshot { screen: String, out: PathBuf },
    /// Stop the service.
    Quit,
}

fn absolute(p: &Path, cwd: &Path) -> PathBuf {
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        cwd.join(p)
    }
}

/// The request for a command. Paths are made absolute against `cwd`, and
/// a `set` argument naming an existing folder is sent as its absolute path.
pub fn to_request(cmd: &Command, cwd: &Path) -> Request {
    match cmd {
        Command::Status => Request::Status,
        Command::Set { wallpaper, screen } => {
            let as_path = absolute(Path::new(wallpaper), cwd);
            let wallpaper = if as_path.is_dir() {
                as_path.to_string_lossy().to_string()
            } else {
                wallpaper.clone()
            };
            Request::Set {
                wallpaper,
                screen: screen.clone(),
            }
        }
        Command::Clear { screen } => Request::Clear {
            screen: screen.clone(),
        },
        Command::Pause => Request::Pause,
        Command::Resume => Request::Resume,
        Command::Reload => Request::Reload,
        Command::List => Request::List,
        Command::Snapshot { screen, out } => Request::Snapshot {
            screen: screen.clone(),
            out: absolute(out, cwd),
        },
        Command::Quit => Request::Quit,
    }
}
