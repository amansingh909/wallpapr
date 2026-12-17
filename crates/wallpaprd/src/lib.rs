//! The Wallpapr service's decisions, kept apart from Wayland and GL so they
//! can be tested on their own, and the loaded wallpapers.

pub mod config;
pub mod instances;
pub mod library;
pub mod policy;
pub mod power;
pub mod presets;
pub mod process;
pub mod rules;
pub mod schedule;
pub mod service;
pub mod state;
pub mod tray;
