//! Melo's live listener count (the `stats-api` Worker in the Android repo).
//!
//! While Melo is open or playing it sends a random install id, the platform `"pc"` and
//! `"open": true` every few minutes, and `"open": false` once it is neither. Nothing about
//! the account, the music or the device is sent.

use serde::{Deserialize, Serialize};

use crate::{Http, Result};

/// Where released apps send their pings.
pub const ENDPOINT: &str = "https://api.melo.aarushsagar.com/api/presence";
/// Used until the server names its own interval.
pub const DEFAULT_INTERVAL_SECS: u64 = 300;

#[derive(Debug, Serialize, PartialEq)]
pub struct Ping<'a> {
    pub id: &'a str,
    pub platform: &'static str,
    pub open: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Reply {
    interval_sec: Option<u64>,
}

/// Sends one ping and returns how many seconds to wait before the next, as the server
/// asks, held between one minute and one hour like the Android app does.
pub fn ping(http: &Http, install_id: &str, open: bool) -> Result<u64> {
    let reply: Option<Reply> = http.post_json(
        ENDPOINT,
        &[],
        &Ping {
            id: install_id,
            platform: "pc",
            open,
        },
    )?;
    Ok(interval(reply.and_then(|r| r.interval_sec)))
}

fn interval(asked: Option<u64>) -> u64 {
    asked.unwrap_or(DEFAULT_INTERVAL_SECS).clamp(60, 3600)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pings_in_the_shape_the_server_reads() {
        let json = serde_json::to_string(&Ping {
            id: "6f1c",
            platform: "pc",
            open: true,
        })
        .unwrap();
        assert_eq!(json, r#"{"id":"6f1c","platform":"pc","open":true}"#);
    }

    #[test]
    fn keeps_the_interval_within_bounds() {
        assert_eq!(interval(None), 300);
        assert_eq!(interval(Some(5)), 60);
        assert_eq!(interval(Some(99_999)), 3600);
        assert_eq!(interval(Some(120)), 120);
    }
}
