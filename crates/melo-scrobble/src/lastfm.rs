//! The Last.fm scrobbling API, also spoken by Libre.fm. Every call is signed with the key's
//! secret, and the ones made for an account carry its session key.
//!
//! Signing in never takes a password: Melo asks for a request token, the person approves it on
//! the service's own website, and the token is traded for a session key.

use std::collections::BTreeMap;

use md5::{Digest, Md5};
use melo_net::Http;
use serde::Deserialize;
use serde_json::Value;

use crate::outbox::Delivery;
use crate::{Error, Result, Service};

/// Error numbers that mean the session or the key is no good, so the person must sign in again.
pub const SIGNED_OUT_CODES: [i64; 4] = [4, 9, 10, 26];
/// `auth.getSession` before the person approved the token.
pub const TOKEN_NOT_AUTHORIZED: i64 = 14;
/// `auth.getSession` with a token that expired or is unknown.
pub const TOKEN_EXPIRED: i64 = 15;

/// A signed-in account.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Session {
    pub name: String,
    pub key: String,
}

#[derive(Deserialize)]
struct Authentication {
    session: Session,
}

/// A Last.fm-protocol client for one service and key.
#[derive(Clone)]
pub struct LastFm {
    service: Service,
    endpoint: String,
    api_key: String,
    secret: String,
    http: Http,
}

impl LastFm {
    /// The client for `service`, with a pasted key if there is one, else the built-in key.
    pub fn for_service(service: Service, api_key: &str, api_secret: &str) -> Option<Self> {
        let endpoint = service.endpoint()?;
        let (key, secret) = if !api_key.trim().is_empty() && !api_secret.trim().is_empty() {
            (api_key.trim().to_string(), api_secret.trim().to_string())
        } else {
            service.built_in_key()?
        };
        Some(Self::new(service, endpoint, &key, &secret))
    }

    pub fn new(service: Service, endpoint: &str, api_key: &str, secret: &str) -> Self {
        Self {
            service,
            endpoint: endpoint.to_string(),
            api_key: api_key.to_string(),
            secret: secret.to_string(),
            http: Http::new(),
        }
    }

    /// Step one of signing in: a request token the person approves on the website.
    pub fn get_token(&self) -> Result<String> {
        let reply = self.call("auth.getToken", None, &[])?;
        reply
            .get("token")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| Error::Parse("no token in the reply".into()))
    }

    /// The page where the person approves `token` for this key.
    pub fn auth_url(&self, token: &str) -> String {
        let base = match self.service {
            Service::LibreFm => "https://libre.fm/api/auth/",
            _ => "https://www.last.fm/api/auth/",
        };
        format!(
            "{base}?api_key={}&token={}",
            encode(&self.api_key),
            encode(token)
        )
    }

    /// Step two: trades an approved token for a session. Until the person approves it this
    /// fails with [`TOKEN_NOT_AUTHORIZED`].
    pub fn get_session(&self, token: &str) -> Result<Session> {
        let reply = self.call("auth.getSession", None, &[("token", token)])?;
        serde_json::from_value::<Authentication>(reply)
            .map(|a| a.session)
            .map_err(|e| Error::Parse(e.to_string()))
    }

    /// Says what is playing now. Best effort: a missed one isn't worth a retry.
    pub fn update_now_playing(&self, session_key: &str, listen: &NowPlaying) -> Result<()> {
        let duration = listen.duration_secs.to_string();
        let mut params = vec![
            ("artist", listen.artist.as_str()),
            ("track", listen.track.as_str()),
        ];
        if let Some(album) = listen.album.as_deref().filter(|a| !a.trim().is_empty()) {
            params.push(("album", album));
        }
        if listen.duration_secs > 0 {
            params.push(("duration", duration.as_str()));
        }
        self.call("track.updateNowPlaying", Some(session_key), &params)
            .map(|_| ())
    }

    /// Sends one listen and says whether to keep it for another try.
    pub fn scrobble(
        &self,
        session_key: &str,
        listen: &NowPlaying,
        timestamp_secs: i64,
    ) -> Delivery {
        let timestamp = timestamp_secs.to_string();
        let duration = listen.duration_secs.to_string();
        let mut params = vec![
            ("artist[0]", listen.artist.as_str()),
            ("track[0]", listen.track.as_str()),
            ("timestamp[0]", timestamp.as_str()),
        ];
        if let Some(album) = listen.album.as_deref().filter(|a| !a.trim().is_empty()) {
            params.push(("album[0]", album));
        }
        if listen.duration_secs > 0 {
            params.push(("duration[0]", duration.as_str()));
        }
        match self.call("track.scrobble", Some(session_key), &params) {
            Ok(_) => Delivery::Sent,
            Err(e) => classify(&e),
        }
    }

    /// Calls a signed method and returns the reply, or the service's error.
    fn call(
        &self,
        method: &str,
        session_key: Option<&str>,
        extra: &[(&str, &str)],
    ) -> Result<Value> {
        let mut params: BTreeMap<&str, &str> = BTreeMap::new();
        params.insert("method", method);
        params.insert("api_key", &self.api_key);
        if let Some(sk) = session_key {
            params.insert("sk", sk);
        }
        for (k, v) in extra {
            params.insert(k, v);
        }
        let signature = sign(&params, &self.secret);
        let mut body: Vec<String> = params
            .iter()
            .map(|(k, v)| format!("{}={}", encode(k), encode(v)))
            .collect();
        body.push(format!("api_sig={signature}"));
        body.push("format=json".into());
        let reply = self.http.raw(
            "POST",
            &self.endpoint,
            &[("Content-Type", "application/x-www-form-urlencoded")],
            Some(body.join("&").as_bytes()),
        )?;
        read(reply.status, &reply.body)
    }
}

/// What a listen is, for the services.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NowPlaying {
    pub artist: String,
    pub track: String,
    pub album: Option<String>,
    pub duration_secs: u32,
}

/// Errors come back as `{"error":n,"message":"…"}`, often with a 4xx status too.
fn read(status: u16, body: &[u8]) -> Result<Value> {
    let value: Option<Value> = serde_json::from_slice(body).ok();
    if let Some(v) = &value
        && let Some(code) = v.get("error").and_then(Value::as_i64)
    {
        return Err(Error::Service {
            code,
            message: v
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("The service refused.")
                .to_string(),
        });
    }
    if !(200..300).contains(&status) {
        return Err(Error::Service {
            code: i64::from(status),
            message: format!("The service answered {status}."),
        });
    }
    value.ok_or_else(|| Error::Parse("the reply wasn't JSON".into()))
}

/// Whether a failed scrobble is worth another try.
pub fn classify(e: &Error) -> Delivery {
    match e {
        Error::Network(m) | Error::Parse(m) => Delivery::Transient {
            reason: m.clone(),
            retry_after_ms: None,
        },
        Error::Service { code, message } => match *code {
            29 | 429 => Delivery::Transient {
                reason: "rate limited".into(),
                retry_after_ms: Some(crate::outbox::RATE_LIMIT_WAIT_MS),
            },
            8 | 11 | 16 | 408 | 500..=599 => Delivery::Transient {
                reason: message.clone(),
                retry_after_ms: None,
            },
            _ => Delivery::Permanent(message.clone()),
        },
    }
}

/// The API signature: md5 of every parameter's name and value in name order, then the secret.
fn sign(params: &BTreeMap<&str, &str>, secret: &str) -> String {
    let mut hasher = Md5::new();
    for (k, v) in params {
        hasher.update(k.as_bytes());
        hasher.update(v.as_bytes());
    }
    hasher.update(secret.as_bytes());
    hex(&hasher.finalize())
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_signature_covers_every_parameter_in_order() {
        let mut params = BTreeMap::new();
        params.insert("method", "auth.getToken");
        params.insert("api_key", "key");
        // md5("api_keykeymethodauth.getTokensecret")
        let expected = {
            let mut h = Md5::new();
            h.update(b"api_keykeymethodauth.getTokensecret");
            hex(&h.finalize())
        };
        assert_eq!(sign(&params, "secret"), expected);
        assert_eq!(expected.len(), 32);
    }

    #[test]
    fn the_services_errors_are_read_and_sorted() {
        let err = read(403, br#"{"error":9,"message":"Invalid session key"}"#).unwrap_err();
        assert!(matches!(&err, Error::Service { code: 9, .. }));
        assert!(matches!(classify(&err), Delivery::Permanent(_)));
        let busy = read(200, br#"{"error":16,"message":"Try again"}"#).unwrap_err();
        assert!(matches!(classify(&busy), Delivery::Transient { .. }));
        let limited = read(429, b"slow down").unwrap_err();
        assert!(matches!(
            classify(&limited),
            Delivery::Transient {
                retry_after_ms: Some(_),
                ..
            }
        ));
        assert!(read(200, br#"{"token":"t"}"#).is_ok());
    }

    #[test]
    fn the_approval_page_is_the_services_own() {
        let lastfm = LastFm::new(
            Service::LastFm,
            "https://ws.audioscrobbler.com/2.0/",
            "k y",
            "s",
        );
        assert_eq!(
            lastfm.auth_url("t1"),
            "https://www.last.fm/api/auth/?api_key=k%20y&token=t1"
        );
        let libre = LastFm::for_service(Service::LibreFm, "", "").unwrap();
        assert!(
            libre
                .auth_url("t")
                .starts_with("https://libre.fm/api/auth/")
        );
        assert!(LastFm::for_service(Service::ListenBrainz, "", "").is_none());
    }
}
