//! Melody core: storage, settings, events and the platform interfaces.
//! This crate has no Tauri dependency.

pub mod db;
pub mod error;
pub mod events;
pub mod logging;
pub mod platform;
pub mod settings;

pub use error::{AppError, Result};
