//! Login5: exchanging a credential for an access token and a stored credential that signs in
//! again later. Follows `protocol/03-login5.md`.
//!
//! Melo signs in with a code Spotify emails (no password), and afterwards with the stored
//! credential that sign-in returns.

use std::time::Instant;

use melo_net::Http;

use crate::client_token::{deadline, is_token};
use crate::proto::{self, Proto};
use crate::{Error, Result, android, hashcash, transport};

/// `LoginRequest` fields of the credentials Melo sends.
const STORED_CREDENTIAL: u32 = 100;
const EMAIL_ADDRESS: u32 = 111;

/// The long-lived secret that signs in again without a code. Keep it private, never log it.
#[derive(Clone, PartialEq, Eq)]
pub struct StoredCredential {
    pub username: String,
    pub data: Vec<u8>,
}

impl std::fmt::Debug for StoredCredential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoredCredential")
            .field("username", &self.username)
            .finish_non_exhaustive()
    }
}

/// A signed-in access token.
#[derive(Clone)]
pub struct Grant {
    pub access_token: String,
    pub renew_at: Instant,
    /// Present on a new sign-in, and when Spotify rotates the saved one.
    pub credential: Option<StoredCredential>,
}

impl Grant {
    pub fn valid(&self) -> bool {
        Instant::now() < self.renew_at
    }
}

impl std::fmt::Debug for Grant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Grant")
            .field("renew_at", &self.renew_at)
            .field("credential", &self.credential)
            .finish_non_exhaustive()
    }
}

/// Where a sign-in stands after a request.
#[derive(Debug)]
pub(crate) enum Step {
    Done(Grant),
    /// Spotify emailed a code of `length` digits; answer with [`Attempt::answer`].
    NeedsCode {
        length: usize,
        attempt: Attempt,
    },
}

/// A sign-in under way, waiting for the emailed code.
#[derive(Debug)]
pub(crate) struct Attempt {
    version: u8,
    flow_id: Option<String>,
    method: u32,
    credential: Vec<u8>,
    context: Vec<u8>,
    /// The answers to the other challenges, with `None` where the code goes.
    solutions: Vec<Option<Vec<u8>>>,
}

/// Starts signing in with `email`. Spotify answers by emailing a code.
pub(crate) fn email(http: &Http, client_token: &str, device_id: &str, email: &str) -> Result<Step> {
    let attempt = Attempt {
        version: 4,
        flow_id: Some(uuid::Uuid::new_v4().to_string()),
        method: EMAIL_ADDRESS,
        credential: proto::message(|w| {
            w.string(1, email);
        }),
        context: Vec::new(),
        solutions: Vec::new(),
    };
    attempt.run(http, client_token, device_id, false)
}

/// Signs in again with a stored credential.
pub(crate) fn restore(
    http: &Http,
    client_token: &str,
    device_id: &str,
    saved: &StoredCredential,
) -> Result<Grant> {
    let attempt = Attempt {
        version: 3,
        flow_id: None,
        method: STORED_CREDENTIAL,
        credential: proto::message(|w| {
            w.string(1, &saved.username);
            w.bytes(2, &saved.data);
        }),
        context: Vec::new(),
        solutions: Vec::new(),
    };
    match attempt.run(http, client_token, device_id, false)? {
        Step::Done(grant) => Ok(grant),
        // A saved credential that needs a code is no longer enough.
        Step::NeedsCode { .. } => Err(Error::SignInRequired),
    }
}

impl Attempt {
    /// Sends the emailed code.
    pub fn answer(
        mut self,
        http: &Http,
        client_token: &str,
        device_id: &str,
        code: &str,
    ) -> Result<Step> {
        let code = code.trim();
        if code.is_empty() || !code.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(Error::Refused("Enter the code from Spotify's email".into()));
        }
        let answer = proto::message(|w| {
            w.message(2, |w| {
                w.string(1, code);
            });
        });
        for slot in &mut self.solutions {
            if slot.is_none() {
                *slot = Some(answer.clone());
            }
        }
        self.run(http, client_token, device_id, true)
    }

    fn run(
        mut self,
        http: &Http,
        client_token: &str,
        device_id: &str,
        mut code_sent: bool,
    ) -> Result<Step> {
        for _ in 0..4 {
            let body = self.request(device_id);
            let url = format!("https://login5.spotify.com/v{}/login", self.version);
            let reply = match transport::post(http, &url, &[("client-token", client_token)], &body)
            {
                Ok(bytes) => Proto::parse(&bytes)?,
                Err(Error::Status { status: 400 }) => {
                    return Err(Error::Protocol(format!(
                        "Spotify refused sign-in protocol v{}",
                        self.version
                    )));
                }
                Err(e) => return Err(e),
            };
            if let Some(ok) = reply.message(1) {
                return Ok(Step::Done(read_grant(&ok)?));
            }
            if let Some(error) = reply.uint(2) {
                return Err(self.refusal(error, code_sent));
            }
            self.context = reply
                .bytes(5)
                .ok_or_else(|| {
                    Error::Protocol("sign-in sent a challenge without its context".into())
                })?
                .to_vec();
            let challenges = reply.message(3).map(|c| c.messages(1)).unwrap_or_default();
            if challenges.is_empty() || challenges.len() > 4 {
                return Err(Error::Protocol(
                    "sign-in sent an unexpected challenge".into(),
                ));
            }
            self.solutions.clear();
            let mut code_length = None;
            for challenge in &challenges {
                if let Some(hashcash) = challenge.message(1) {
                    let prefix = hashcash.bytes(1).ok_or_else(|| {
                        Error::Protocol("sign-in sent an invalid Hashcash challenge".into())
                    })?;
                    let bits = u32::try_from(hashcash.uint(2).unwrap_or(0)).unwrap_or(u32::MAX);
                    let started = Instant::now();
                    let suffix = hashcash::solve(&self.context, prefix, bits)?;
                    let took = started.elapsed();
                    self.solutions.push(Some(proto::message(|w| {
                        w.message(1, |w| {
                            w.bytes(1, &suffix);
                            w.message(2, |w| {
                                w.uint(1, took.as_secs());
                                w.uint(2, u64::from(took.subsec_nanos()));
                            });
                        });
                    })));
                } else if let Some(code) = challenge.message(2) {
                    let length = code
                        .uint(2)
                        .and_then(|n| usize::try_from(n).ok())
                        .filter(|n| (1..=12).contains(n))
                        .unwrap_or(6);
                    code_length = Some(length);
                    self.solutions.push(None);
                } else {
                    return Err(Error::Refused(
                        "Spotify asked for a check Melo can't show yet. Try again later".into(),
                    ));
                }
            }
            if let Some(length) = code_length {
                return Ok(Step::NeedsCode {
                    length,
                    attempt: self,
                });
            }
            code_sent = false;
        }
        Err(Error::Protocol(
            "sign-in keeps renewing its challenge".into(),
        ))
    }

    fn request(&self, device_id: &str) -> Vec<u8> {
        proto::message(|w| {
            w.message(1, |w| {
                w.string(1, android::CLIENT_ID);
                w.string(2, device_id);
            });
            if !self.context.is_empty() {
                w.bytes(2, &self.context);
            }
            if !self.solutions.is_empty() {
                w.message(3, |w| {
                    for solution in self.solutions.iter().flatten() {
                        w.bytes(1, solution);
                    }
                });
            }
            if let Some(flow_id) = &self.flow_id {
                w.string(6, flow_id);
            }
            w.bytes(self.method, &self.credential);
        })
    }

    fn refusal(&self, error: u64, code_sent: bool) -> Error {
        match error {
            1 if self.method == EMAIL_ADDRESS && code_sent => {
                Error::Refused("Spotify didn't accept that code. Start signing in again".into())
            }
            1 if self.method == STORED_CREDENTIAL => Error::SignInRequired,
            1 => Error::Refused("Spotify didn't accept that email address".into()),
            3 => Error::Protocol(format!(
                "Spotify refused sign-in protocol v{}",
                self.version
            )),
            5 => Error::Refused("Spotify doesn't know an account with that email address".into()),
            6 | 8 => Error::RateLimited(None),
            other => Error::Refused(format!("Spotify refused the sign-in (code {other})")),
        }
    }
}

fn read_grant(ok: &Proto) -> Result<Grant> {
    let access_token = ok
        .text(2)
        .filter(|t| is_token(t))
        .ok_or_else(|| Error::Protocol("sign-in sent an invalid access token".into()))?;
    let expires_in = ok
        .uint(4)
        .filter(|s| *s > 0)
        .ok_or_else(|| Error::Protocol("sign-in sent a token with no lifetime".into()))?;
    let username = ok.text(1).filter(|u| !u.is_empty());
    let credential = ok
        .bytes(3)
        .filter(|b| !b.is_empty())
        .zip(username)
        .map(|(data, username)| StoredCredential {
            username,
            data: data.to_vec(),
        });
    Ok(Grant {
        access_token,
        renew_at: deadline(expires_in)?,
        credential,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attempt() -> Attempt {
        Attempt {
            version: 4,
            flow_id: Some("flow".into()),
            method: EMAIL_ADDRESS,
            credential: proto::message(|w| {
                w.string(1, "a@example.com");
            }),
            context: b"ctx".to_vec(),
            solutions: vec![Some(b"hash".to_vec()), None],
        }
    }

    #[test]
    fn the_request_carries_the_flow_context_and_solutions() {
        let mut a = attempt();
        a.solutions[1] = Some(b"code".to_vec());
        let req = Proto::parse(&a.request("dev")).unwrap();
        let client = req.message(1).unwrap();
        assert_eq!(client.text(1).as_deref(), Some(android::CLIENT_ID));
        assert_eq!(client.text(2).as_deref(), Some("dev"));
        assert_eq!(req.bytes(2), Some(&b"ctx"[..]));
        let solutions: Vec<_> = req
            .message(3)
            .unwrap()
            .all_bytes(1)
            .map(<[u8]>::to_vec)
            .collect();
        assert_eq!(solutions, vec![b"hash".to_vec(), b"code".to_vec()]);
        assert_eq!(req.text(6).as_deref(), Some("flow"));
        let email = req.message(EMAIL_ADDRESS).unwrap();
        assert_eq!(email.text(1).as_deref(), Some("a@example.com"));
    }

    #[test]
    fn a_grant_keeps_the_stored_credential() {
        let ok = proto::message(|w| {
            w.string(1, "user1");
            w.string(2, "BQAtoken");
            w.bytes(3, b"secret");
            w.uint(4, 3600);
        });
        let grant = read_grant(&Proto::parse(&ok).unwrap()).unwrap();
        assert_eq!(grant.access_token, "BQAtoken");
        assert!(grant.valid());
        let saved = grant.credential.unwrap();
        assert_eq!(saved.username, "user1");
        assert_eq!(saved.data, b"secret");
        // The secret never shows up in logs.
        assert!(!format!("{saved:?}").contains("secret"));
    }

    #[test]
    fn a_wrong_code_and_a_bad_saved_credential_say_what_to_do() {
        let a = attempt();
        assert!(matches!(a.refusal(1, true), Error::Refused(m) if m.contains("code")));
        let stored = Attempt {
            method: STORED_CREDENTIAL,
            ..attempt()
        };
        assert!(matches!(stored.refusal(1, false), Error::SignInRequired));
        assert!(matches!(a.refusal(6, false), Error::RateLimited(_)));
    }
}
