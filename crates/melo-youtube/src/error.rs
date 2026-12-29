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

impl Error {
    /// Whether this is an answer YouTube gives a network or session it has blocked, whatever
    /// the song: the bot check, or "This content isn't available", which GitHub's machines
    /// got instead from 28 December 2026. A single song can be refused in the second way too,
    /// so on its own this proves nothing: see [`crate::YouTube::refuses_public_videos`].
    ///
    /// A song that is gone says "This video is unavailable", and an app YouTube no longer
    /// serves says so in other words, so neither counts.
    pub fn may_be_a_block(&self) -> bool {
        match self {
            Error::BotCheck => true,
            Error::Unplayable(reason) => reason
                .replace('\u{2019}', "'")
                .to_lowercase()
                .starts_with("this content isn't available"),
            _ => false,
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_youtubes_blanket_refusals_may_be_a_block() {
        let unplayable = |reason: &str| Error::Unplayable(reason.into());
        assert!(Error::BotCheck.may_be_a_block());
        assert!(unplayable("This content isn\u{2019}t available.").may_be_a_block());
        assert!(unplayable("This content isn't available, try again later.").may_be_a_block());

        for reason in [
            "This video is unavailable",
            "This video is not available",
            "The following content is not available on this app.",
            "Sign in to confirm your age",
        ] {
            assert!(!unplayable(reason).may_be_a_block(), "{reason}");
        }
        assert!(!Error::NoStream("no addresses".into()).may_be_a_block());
        assert!(!Error::Status(403).may_be_a_block());
    }
}
