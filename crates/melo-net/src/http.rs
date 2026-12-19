//! A small blocking HTTP client with Melo's TLS setup and timeouts.

use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig};

use crate::{Error, Result};

/// Replies larger than this are refused rather than read into memory.
const MAX_BODY_BYTES: u64 = 8 * 1024 * 1024;

/// How Melo names itself to the services it calls, as LRCLIB and ListenBrainz ask.
pub fn user_agent() -> String {
    format!(
        "Melo/{} (Melo Desktop; https://github.com/aarush-io/melo-desktop)",
        env!("CARGO_PKG_VERSION")
    )
}

/// A reply read as bytes.
#[derive(Debug, Clone)]
pub struct RawReply {
    pub status: u16,
    pub body: Vec<u8>,
    /// Seconds the server asked to wait, with a 429.
    pub retry_after: Option<u64>,
}

/// A reply read as it arrives.
pub struct Download {
    pub status: u16,
    /// The body's length, when the server says.
    pub length: Option<u64>,
    /// The whole file's size, from a ranged reply.
    pub total: Option<u64>,
    pub content_type: Option<String>,
    pub body: Box<dyn std::io::Read + Send>,
}

#[derive(Clone)]
pub struct Http {
    agent: Agent,
}

impl Default for Http {
    fn default() -> Self {
        Self::new()
    }
}

impl Http {
    // ring is marked deprecated for lacking post-quantum key exchange; the alternative,
    // aws-lc-rs, carries the OpenSSL licence, which GPL-3.0 can't take.
    #[allow(deprecated)]
    pub fn new() -> Self {
        let tls = TlsConfig::builder()
            // The system's certificates, so networks that inspect traffic keep working.
            .root_certs(RootCerts::PlatformVerifier)
            .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .build();
        let agent = Agent::config_builder()
            .tls_config(tls)
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_recv_response(Some(Duration::from_secs(20)))
            .timeout_per_read(Some(Duration::from_secs(30)))
            // Error statuses come back as replies, so their bodies can be read.
            .http_status_as_error(false)
            .user_agent(user_agent())
            .build()
            .new_agent();
        Self { agent }
    }

    /// GETs `url` and reads the reply as JSON. `None` for 404.
    pub fn get_json<T: DeserializeOwned>(
        &self,
        url: &str,
        headers: &[(&str, &str)],
    ) -> Result<Option<T>> {
        let mut req = self.agent.get(url);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let res = req.call()?;
        Self::read(res)
    }

    /// POSTs `body` as JSON and reads the reply as JSON. `None` for 404.
    pub fn post_json<B: Serialize, T: DeserializeOwned>(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        body: &B,
    ) -> Result<Option<T>> {
        let mut req = self.agent.post(url);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let res = req.send_json(body)?;
        Self::read(res)
    }

    /// POSTs a form and reads the reply as JSON. `None` for 404.
    pub fn post_form<T: DeserializeOwned>(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        form: &[(&str, &str)],
    ) -> Result<Option<T>> {
        let mut req = self.agent.post(url);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let res = req.send_form(form.iter().copied())?;
        Self::read(res)
    }

    /// GETs `url` for reading as it arrives. Returns the status, the body's length when the
    /// server says, the total size from a `Content-Range` reply, and the body.
    pub fn get_reader(&self, url: &str, headers: &[(&str, &str)]) -> Result<Download> {
        let mut req = self.agent.get(url);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let res = req.call()?;
        let header = |name: &str| {
            res.headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned)
        };
        let length = header("content-length").and_then(|v| v.trim().parse().ok());
        // "bytes 0-0/12345": the whole file's size.
        let total = header("content-range")
            .and_then(|v| v.rsplit('/').next().map(str::to_owned))
            .and_then(|v| v.trim().parse().ok());
        let content_type = header("content-type");
        Ok(Download {
            status: res.status().as_u16(),
            length,
            total,
            content_type,
            body: Box::new(res.into_body().into_reader()),
        })
    }

    /// GETs `url` and returns the raw bytes.
    pub fn get_bytes(&self, url: &str, limit: u64) -> Result<Vec<u8>> {
        let mut res = self.agent.get(url).call()?;
        let status = res.status().as_u16();
        if status >= 400 {
            return Err(Error::Status {
                status,
                message: String::new(),
            });
        }
        Ok(res.body_mut().with_config().limit(limit).read_to_vec()?)
    }

    /// Sends raw bytes (or nothing, for a GET) and returns the status, the reply's bytes and
    /// the `Retry-After` seconds, if the server sent any. Error statuses are returned, not
    /// raised, so callers can read protocol replies that come with them.
    pub fn raw(
        &self,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> Result<RawReply> {
        let res = match (method, body) {
            ("GET", _) => {
                let mut req = self.agent.get(url);
                for (k, v) in headers {
                    req = req.header(*k, *v);
                }
                req.call()?
            }
            (_, body) => {
                let mut req = match method {
                    "PUT" => self.agent.put(url),
                    "DELETE" => {
                        let mut req = self.agent.delete(url).force_send_body();
                        for (k, v) in headers {
                            req = req.header(*k, *v);
                        }
                        let res = req.send(body.unwrap_or_default())?;
                        return Self::raw_reply(res);
                    }
                    _ => self.agent.post(url),
                };
                for (k, v) in headers {
                    req = req.header(*k, *v);
                }
                req.send(body.unwrap_or_default())?
            }
        };
        Self::raw_reply(res)
    }

    fn raw_reply(mut res: ureq::http::Response<ureq::Body>) -> Result<RawReply> {
        let status = res.status().as_u16();
        let retry_after = res
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse().ok());
        let body = res
            .body_mut()
            .with_config()
            .limit(MAX_BODY_BYTES)
            .read_to_vec()?;
        Ok(RawReply {
            status,
            body,
            retry_after,
        })
    }

    fn read<T: DeserializeOwned>(mut res: ureq::http::Response<ureq::Body>) -> Result<Option<T>> {
        let status = res.status().as_u16();
        if status == 404 {
            return Ok(None);
        }
        let text = res
            .body_mut()
            .with_config()
            .limit(MAX_BODY_BYTES)
            .read_to_string()?;
        if status >= 400 {
            let message: String = text.chars().take(300).collect();
            return Err(Error::Status { status, message });
        }
        serde_json::from_str(&text)
            .map(Some)
            .map_err(|e| Error::Parse(e.to_string()))
    }
}
