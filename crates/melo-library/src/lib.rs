//! Storage for Melo Desktop.
//!
//! One SQLite file holds everything the app keeps between runs. Schema changes
//! are plain SQL files in `migrations/`, applied in order when the database
//! opens. Later milestones add the library, downloads and backups here.

mod db;
mod error;
mod migrations;
mod settings;

pub use db::Database;
pub use error::{Error, Result};
