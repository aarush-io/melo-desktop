//! Melo Together for Melo Desktop: rooms where phones and PCs play the same song at the same
//! moment.
//!
//! The server and the protocol are Melo's own, shared with Melo for Android; the contract is
//! <https://github.com/aarush-io/melo/blob/main/backend/README.md>. This crate holds the room
//! as this device sees it ([`room`]), the server's clock ([`clock`]), the decisions that keep a
//! player in step ([`follow`]) and the connection ([`client`]). It never touches a player
//! itself: the app carries out what [`follow`] decides.

pub mod client;
pub mod clock;
pub mod control;
pub mod follow;
pub mod invite;
pub mod models;
pub mod room;
mod socket;

pub use client::{Event, Identity, Together};
pub use control::Control;
pub use invite::RoomInvite;
pub use models::*;
pub use room::{Connection, EndReason, Notice, RoomState};

/// The server a new room is made on, unless the person sets another.
pub const DEFAULT_SERVER: &str = "https://melo-together.onrender.com";

/// What can go wrong with a room.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The server refused, with its machine-readable reason.
    #[error("{message}")]
    Refused {
        code: String,
        message: String,
        status: u16,
    },
    #[error("network error: {0}")]
    Network(String),
    #[error("unexpected reply: {0}")]
    Parse(String),
    #[error("{0}")]
    Other(String),
}

impl From<melo_net::Error> for Error {
    fn from(e: melo_net::Error) -> Self {
        match e {
            melo_net::Error::Network(m) => Error::Network(m),
            melo_net::Error::Parse(m) => Error::Parse(m),
            other => Error::Other(other.to_string()),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;
