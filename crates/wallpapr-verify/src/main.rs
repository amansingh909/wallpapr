//! wallpapr-verify: offscreen renders and checks for Wallpapr.

use clap::{CommandFactory, Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "wallpapr-verify",
    about = "Render Wallpapr scenes offscreen and check them"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    if cli.cmd.is_none() {
        Cli::command().print_help()?;
    }
    Ok(())
}
