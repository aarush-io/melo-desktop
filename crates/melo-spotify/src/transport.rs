//! Sending Spotify's Protobuf requests, with the Android app's headers.

use melo_net::Http;

use crate::{Error, Result, android};

pub(crate) const PROTOBUF: &str = "application/x-protobuf";

/// POSTs `body` and returns the reply's bytes. A 429 becomes [`Error::RateLimited`] and any
/// other status but 200 an [`Error::Status`].
pub(crate) fn post(
    http: &Http,
    url: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> Result<Vec<u8>> {
    let mut all = vec![
        ("Accept", PROTOBUF),
        ("Content-Type", PROTOBUF),
        ("User-Agent", android::USER_AGENT),
    ];
    all.extend_from_slice(headers);
    let reply = http.raw("POST", url, &all, Some(body))?;
    match reply.status {
        200 => Ok(reply.body),
        429 => Err(Error::RateLimited(reply.retry_after)),
        status => Err(Error::Status { status }),
    }
}
