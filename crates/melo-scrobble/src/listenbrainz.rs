//! ListenBrainz's submit API. Signing in is a user token from the person's ListenBrainz
//! settings page.

use melo_net::Http;
use serde_json::{Value, json};

use crate::lastfm::NowPlaying;
use crate::outbox::{Delivery, RATE_LIMIT_WAIT_MS};
use crate::{Error, Result};

const SUBMIT_URL: &str = "https://api.listenbrainz.org/1/submit-listens";
const VALIDATE_URL: &str = "https://api.listenbrainz.org/1/validate-token";
/// Where a person finds their token.
pub const SETTINGS_URL: &str = "https://listenbrainz.org/settings/";
/// ListenBrainz refuses listens dated before this.
const MIN_LISTEN_TIMESTAMP: i64 = 1_033_430_400;

/// The user the token belongs to, or the reason ListenBrainz refused it.
pub fn validate(http: &Http, token: &str) -> Result<String> {
    let auth = format!("Token {}", token.trim());
    let reply = http.raw("GET", VALIDATE_URL, &[("Authorization", &auth)], None)?;
    let body: Value = serde_json::from_slice(&reply.body).unwrap_or(Value::Null);
    if body.get("valid").and_then(Value::as_bool) == Some(true) {
        return Ok(body
            .get("user_name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string());
    }
    Err(Error::Service {
        code: i64::from(reply.status),
        message: body
            .get("message")
            .and_then(Value::as_str)
            .filter(|m| !m.is_empty())
            .unwrap_or("ListenBrainz didn't accept that token.")
            .to_string(),
    })
}

/// Says what is playing now. Best effort.
pub fn playing_now(http: &Http, token: &str, listen: &NowPlaying) -> Result<()> {
    let body = json!({ "listen_type": "playing_now", "payload": [{ "track_metadata": metadata(listen) }] });
    let status = post(http, token, &body)?;
    if (200..300).contains(&status) {
        Ok(())
    } else {
        Err(Error::Service {
            code: i64::from(status),
            message: format!("ListenBrainz answered {status}."),
        })
    }
}

/// Sends one finished listen and says whether to keep it for another try.
pub fn submit(http: &Http, token: &str, listen: &NowPlaying, listened_at_secs: i64) -> Delivery {
    if token.trim().is_empty() {
        return Delivery::Permanent("no token".into());
    }
    let at = if listened_at_secs < MIN_LISTEN_TIMESTAMP {
        now_secs()
    } else {
        listened_at_secs
    };
    let body = json!({
        "listen_type": "single",
        "payload": [{ "listened_at": at, "track_metadata": metadata(listen) }],
    });
    match post(http, token, &body) {
        Ok(status) => classify(status),
        Err(e) => Delivery::Transient {
            reason: e.to_string(),
            retry_after_ms: None,
        },
    }
}

/// A status as a delivery: 401 is a token to replace, 503 an outage to wait out.
pub fn classify(status: u16) -> Delivery {
    match status {
        200..=299 => Delivery::Sent,
        429 => Delivery::Transient {
            reason: "rate limited".into(),
            retry_after_ms: Some(RATE_LIMIT_WAIT_MS),
        },
        401 | 403 => Delivery::Permanent("token rejected".into()),
        408 | 500..=599 => Delivery::Transient {
            reason: format!("HTTP {status}"),
            retry_after_ms: None,
        },
        400..=499 => Delivery::Permanent(format!("HTTP {status}")),
        _ => Delivery::Transient {
            reason: format!("HTTP {status}"),
            retry_after_ms: None,
        },
    }
}

fn metadata(listen: &NowPlaying) -> Value {
    let mut info = json!({ "media_player": "Melo", "submission_client": "Melo Desktop" });
    // ListenBrainz refuses a zero duration, and it is optional.
    if listen.duration_secs > 0 {
        info["duration_ms"] = json!(u64::from(listen.duration_secs) * 1000);
    }
    let mut meta = json!({
        "artist_name": listen.artist,
        "track_name": listen.track,
        "additional_info": info,
    });
    if let Some(album) = listen.album.as_deref().filter(|a| !a.trim().is_empty()) {
        meta["release_name"] = json!(album);
    }
    meta
}

fn post(http: &Http, token: &str, body: &Value) -> Result<u16> {
    let auth = format!("Token {}", token.trim());
    let bytes = serde_json::to_vec(body).map_err(|e| Error::Parse(e.to_string()))?;
    let reply = http.raw(
        "POST",
        SUBMIT_URL,
        &[
            ("Authorization", &auth),
            ("Content-Type", "application/json"),
        ],
        Some(&bytes),
    )?;
    if !(200..300).contains(&reply.status) {
        tracing::warn!(status = reply.status, "ListenBrainz refused a listen");
    }
    Ok(reply.status)
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_listen_carries_only_what_it_has() {
        let listen = NowPlaying {
            artist: "Arijit Singh".into(),
            track: "Kesariya".into(),
            album: None,
            duration_secs: 0,
        };
        let meta = metadata(&listen);
        assert_eq!(meta["track_name"], "Kesariya");
        assert!(meta.get("release_name").is_none());
        assert!(meta["additional_info"].get("duration_ms").is_none());
        let with_album = NowPlaying {
            album: Some("Brahmastra".into()),
            duration_secs: 268,
            ..listen
        };
        let meta = metadata(&with_album);
        assert_eq!(meta["release_name"], "Brahmastra");
        assert_eq!(meta["additional_info"]["duration_ms"], 268_000);
    }

    #[test]
    fn statuses_say_whether_to_try_again() {
        assert_eq!(classify(200), Delivery::Sent);
        assert!(matches!(classify(401), Delivery::Permanent(_)));
        assert!(matches!(classify(503), Delivery::Transient { .. }));
        assert!(matches!(
            classify(429),
            Delivery::Transient {
                retry_after_ms: Some(_),
                ..
            }
        ));
        assert!(matches!(classify(400), Delivery::Permanent(_)));
    }
}
