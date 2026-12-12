//! Melody core: storage, the library, accounts, settings, events and the platform
//! interfaces.
//! This crate has no Tauri dependency.

pub mod accounts;
pub mod db;
pub mod engine;
pub mod error;
pub mod events;
pub mod formats;
pub mod identity;
pub mod library;
pub mod logging;
pub mod lyrics;
pub mod model;
pub mod platform;
pub mod player;
pub mod playlists;
pub mod settings;
mod time;

pub use error::{AppError, Result};
