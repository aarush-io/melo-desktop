//! Shared types for Melo Desktop.
//!
//! This crate holds plain data with no platform, storage or UI code, so every
//! other crate (and the Tauri shell) can depend on it freely.

pub mod settings;

pub use settings::{Settings, StreamQuality, Theme};
