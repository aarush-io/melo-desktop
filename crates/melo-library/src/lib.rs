//! Storage for Melo Desktop.
//!
//! One SQLite file holds everything the app keeps between runs. Schema changes
//! are plain SQL files in `migrations/`, applied in order when the database
//! opens. The local music library lives here too.

mod cache;
mod colour;
mod db;
mod downloads;
mod error;
mod library;
mod migrations;
mod pins;
mod queue;
mod settings;
pub mod tags;

pub use colour::cover_colour;
pub use db::Database;
pub use error::{Error, Result};
pub use library::save_art;
pub use pins::{PLAYS_KEPT, Pin, Play};
