//! The HTTP client every request goes through.

use std::io::Read;
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig};

use crate::{Error, Result};

/// Responses larger than this are refused rather than read into memory.
const MAX_JSON_BYTES: u64 = 16 * 1024 * 1024;
const MAX_PAGE_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Clone)]
pub(crate) struct Http {
    agent: Agent,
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
            .user_agent(crate::music::WEB_USER_AGENT)
            .build()
            .new_agent();
        Self { agent }
    }

    pub fn post_json(&self, url: &str, headers: &[(&str, &str)], body: &Value) -> Result<Value> {
        let mut req = self.agent.post(url);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let mut res = req.send_json(body)?;
        res.body_mut()
            .with_config()
            .limit(MAX_JSON_BYTES)
            .read_json::<Value>()
            .map_err(|e| Error::Parse(e.to_string()))
    }

    pub fn get_text(&self, url: &str, headers: &[(&str, &str)]) -> Result<String> {
        let mut req = self.agent.get(url);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let mut res = req.call()?;
        Ok(res
            .body_mut()
            .with_config()
            .limit(MAX_PAGE_BYTES)
            .read_to_string()?)
    }

    /// Opens `url` for reading as a stream of bytes.
    pub fn get_reader(
        &self,
        url: &str,
        headers: &[(&str, &str)],
    ) -> Result<(Option<u64>, impl Read + use<>)> {
        let mut req = self.agent.get(url);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let res = req.call()?;
        let len = res
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse().ok());
        Ok((len, res.into_body().into_reader()))
    }
}
