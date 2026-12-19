//! The client token, which identifies the installation (not the person) to every Spotify
//! service. Follows `protocol/02-client-token.md`.

use std::time::{Duration, Instant};

use melo_net::Http;

use crate::proto::{self, Proto};
use crate::{Error, Result, android, hashcash, transport};

const URL: &str = "https://clienttoken.spotify.com/v1/clienttoken";

/// A granted client token.
#[derive(Debug, Clone)]
pub(crate) struct ClientToken {
    pub token: String,
    /// Renewed a little before this.
    pub renew_at: Instant,
    /// The hosts it may be sent to; empty means any Spotify host.
    pub domains: Vec<String>,
}

impl ClientToken {
    pub fn valid(&self) -> bool {
        Instant::now() < self.renew_at
    }

    /// The token, if it may be sent to `host`.
    pub fn for_host(&self, host: &str) -> Result<&str> {
        let covered = self.domains.is_empty()
            || self
                .domains
                .iter()
                .any(|d| host == d || host.ends_with(&format!(".{d}")));
        if covered {
            Ok(&self.token)
        } else {
            Err(Error::Protocol(format!(
                "the client token doesn't cover {host}"
            )))
        }
    }
}

/// Asks for a client token for `device_id`, solving the proof of work it may ask for.
pub(crate) fn fetch(http: &Http, device_id: &str) -> Result<ClientToken> {
    let mut request = proto::message(|w| {
        w.uint(1, 1);
        w.message(2, |w| {
            w.string(1, android::VERSION);
            w.string(2, android::CLIENT_ID);
            w.message(3, |w| {
                w.message(1, |w| {
                    w.bytes(1, &device_data());
                });
                w.string(2, device_id);
            });
        });
    });
    for _ in 0..3 {
        let reply = Proto::parse(&transport::post(http, URL, &[], &request)?)?;
        if let Some(grant) = reply.message(2) {
            return read_grant(&grant);
        }
        let challenges = reply.message(3).ok_or_else(|| {
            Error::Protocol("ClientToken answered with neither a token nor a challenge".into())
        })?;
        let state = challenges
            .text(1)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| Error::Protocol("ClientToken's challenge has no state".into()))?;
        let mut answers = Vec::new();
        for challenge in challenges.messages(2) {
            let hashcash = challenge
                .message(4)
                .filter(|_| challenge.uint(1) == Some(3))
                .ok_or_else(|| {
                    Error::Protocol(format!(
                        "ClientToken asked for a check Melo can't do (type {:?})",
                        challenge.uint(1)
                    ))
                })?;
            let prefix = hashcash
                .text(2)
                .and_then(|h| decode_hex(&h))
                .ok_or_else(|| Error::Protocol("ClientToken's Hashcash prefix isn't hex".into()))?;
            let bits = u32::try_from(hashcash.uint(1).unwrap_or(0)).unwrap_or(u32::MAX);
            let suffix = hashcash::solve(&[], &prefix, bits)?;
            answers.push(proto::message(|w| {
                w.uint(1, 3);
                w.message(4, |w| {
                    w.string(1, &encode_hex(&suffix));
                });
            }));
        }
        if answers.is_empty() {
            return Err(Error::Protocol(
                "ClientToken sent an empty challenge".into(),
            ));
        }
        request = proto::message(|w| {
            w.uint(1, 2);
            w.message(3, |w| {
                w.string(1, &state);
                for answer in &answers {
                    w.bytes(2, answer);
                }
            });
        });
    }
    Err(Error::Protocol(
        "ClientToken keeps renewing its challenge".into(),
    ))
}

fn read_grant(grant: &Proto) -> Result<ClientToken> {
    let token = grant
        .text(1)
        .filter(|t| is_token(t))
        .ok_or_else(|| Error::Protocol("ClientToken sent an invalid token".into()))?;
    let expires = grant.uint(2).unwrap_or(0);
    let refresh = grant.uint(3).filter(|s| *s > 0).unwrap_or(expires);
    let domains = grant
        .messages(4)
        .iter()
        .filter_map(|d| d.text(1))
        .map(|d| d.trim_start_matches('.').to_lowercase())
        .filter(|d| !d.is_empty())
        .collect();
    Ok(ClientToken {
        token,
        renew_at: deadline(expires.min(refresh))?,
        domains,
    })
}

/// When to renew something that lasts `seconds`: 10% early, at most 30 s early.
pub(crate) fn deadline(seconds: u64) -> Result<Instant> {
    if seconds == 0 {
        return Err(Error::Protocol("a token with no lifetime".into()));
    }
    let early = (seconds / 10).min(30);
    Ok(Instant::now() + Duration::from_secs(seconds - early))
}

/// Printable ASCII with no spaces, as Spotify's tokens are.
pub(crate) fn is_token(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| (b'!'..=b'~').contains(&b))
}

/// The Android device description the token request carries: a common phone.
fn device_data() -> Vec<u8> {
    proto::message(|w| {
        w.message(1, |w| {
            w.uint(1, 1080);
            w.uint(2, 2424);
            w.uint(3, 411);
            w.uint(4, 420);
            w.uint(5, 420);
        });
        w.string(2, "16");
        w.uint(3, 36);
        w.string(4, "tokay");
        w.string(5, "Pixel 9");
        w.string(6, "google");
        w.string(7, "Google");
        w.uint(8, 15);
        w.string(10, "com.android.vending");
    })
}

fn encode_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

fn decode_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trips() {
        assert_eq!(encode_hex(&[0x0a, 0xff]), "0AFF");
        assert_eq!(decode_hex("0aFF"), Some(vec![0x0a, 0xff]));
        assert_eq!(decode_hex("abc"), None);
        assert_eq!(decode_hex("zz"), None);
    }

    #[test]
    fn a_grant_is_read_with_its_domains() {
        let bytes = proto::message(|w| {
            w.string(1, "AAtoken");
            w.uint(2, 1_209_600);
            w.uint(3, 600);
            w.message(4, |w| {
                w.string(1, ".spotify.com");
            });
        });
        let grant = read_grant(&Proto::parse(&bytes).unwrap()).unwrap();
        assert_eq!(grant.token, "AAtoken");
        assert_eq!(grant.domains, vec!["spotify.com"]);
        assert!(grant.valid());
        assert!(grant.for_host("login5.spotify.com").is_ok());
        assert!(grant.for_host("spotify.com").is_ok());
        assert!(grant.for_host("example.com").is_err());
        // Renewed by the shorter of the two lifetimes, 30 s early.
        assert!(grant.renew_at <= Instant::now() + Duration::from_secs(570));
    }

    #[test]
    fn a_token_with_spaces_is_refused() {
        assert!(!is_token("a b"));
        assert!(!is_token(""));
        assert!(is_token("AAA-_=="));
    }
}
