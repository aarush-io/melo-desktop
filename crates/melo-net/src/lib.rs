//! Melo's own web services, and the HTTP client every non-YouTube request goes through.
//!
//! Every call blocks; run them off the UI thread.

pub mod http;
pub mod stats;

pub use http::{Download, Http, RawReply, user_agent};

/// What can go wrong talking to a web service.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("network error: {0}")]
    Network(String),
    #[error("the server answered {status}: {message}")]
    Status { status: u16, message: String },
    #[error("unexpected reply: {0}")]
    Parse(String),
    #[error("{0}")]
    Other(String),
}

impl From<ureq::Error> for Error {
    fn from(e: ureq::Error) -> Self {
        match e {
            ureq::Error::StatusCode(status) => Error::Status {
                status,
                message: String::new(),
            },
            other => Error::Network(other.to_string()),
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Network(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;
