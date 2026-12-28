use std::io;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("could not reach YouTube: {0}")]
    Network(String),
    #[error("YouTube answered with HTTP {0}")]
    Status(u16),
    #[error("YouTube sent something Melo didn't understand: {0}")]
    Parse(String),
    /// YouTube said no for this song, with its own reason.
    #[error("{0}")]
    Unplayable(String),
    /// YouTube Music answered, and didn't make a change that was asked for.
    #[error("YouTube Music refused the change: {0}")]
    Refused(String),
    /// YouTube's check for automated traffic, which it applies to VPNs and servers.
    #[error(
        "YouTube wants this network to sign in before it plays songs. It does this for VPNs and servers; try again without a VPN"
    )]
    BotCheck,
    /// None of the ways Melo knows gave a playable stream. Usually means YouTube changed
    /// something and `stream.rs` needs an update.
    #[error("YouTube didn't offer a stream Melo can play ({0})")]
    NoStream(String),
    #[error("could not save the song: {0}")]
    Io(#[from] io::Error),
    #[error("stopped")]
    Cancelled,
}

impl From<ureq::Error> for Error {
    fn from(e: ureq::Error) -> Self {
        match e {
            ureq::Error::StatusCode(code) => Error::Status(code),
            ureq::Error::Io(e) => Error::Network(e.to_string()),
            other => Error::Network(other.to_string()),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;
