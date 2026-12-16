//! The Wallpapr service's decisions, kept apart from Wayland and GL so they
//! can be tested on their own.

pub mod config;
pub mod library;
pub mod policy;
pub mod power;
pub mod schedule;
pub mod state;
