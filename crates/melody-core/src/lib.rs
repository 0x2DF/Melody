//! Melody core: storage, the library, settings, events and the platform
//! interfaces.
//! This crate has no Tauri dependency.

pub mod db;
pub mod error;
pub mod events;
pub mod identity;
pub mod library;
pub mod logging;
pub mod model;
pub mod platform;
pub mod settings;
mod time;

pub use error::{AppError, Result};
