//! A Spotify account session: the client token, the access token and the stored credential,
//! renewed when a request needs them.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

use melo_net::Http;

use crate::client_token::{self, ClientToken};
use crate::login5::{self, Attempt, Grant, Step, StoredCredential};
use crate::{Error, Result, android};

const LOGIN5_HOST: &str = "login5.spotify.com";
pub(crate) const SPCLIENT: &str = "https://spclient.wg.spotify.com";
const SPCLIENT_HOST: &str = "spclient.wg.spotify.com";

/// Where a sign-in stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignIn {
    /// Signed in as this Spotify username.
    Done { username: String },
    /// Spotify emailed a code: pass it to [`Session::enter_code`].
    NeedsCode(CodeRequest),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeRequest {
    /// How many characters the code has.
    pub length: usize,
}

/// Told whenever there's a new stored credential to keep, or `None` after signing out.
pub type CredentialListener = Box<dyn Fn(Option<&StoredCredential>) + Send + Sync>;

pub struct Session {
    http: Http,
    /// Random, made once per installation, and sent with every sign-in and token request.
    device_id: String,
    state: Mutex<State>,
    listener: OnceLock<CredentialListener>,
    /// Display names by username, looked up once each; `None` when Spotify gave none.
    pub(crate) names: Mutex<HashMap<String, Option<String>>>,
}

#[derive(Default)]
struct State {
    client: Option<ClientToken>,
    grant: Option<Grant>,
    saved: Option<StoredCredential>,
    pending: Option<Attempt>,
}

impl Session {
    pub fn new(device_id: String) -> Self {
        Self {
            http: Http::new(),
            device_id,
            state: Mutex::new(State::default()),
            listener: OnceLock::new(),
            names: Mutex::new(HashMap::new()),
        }
    }

    /// A new random device id, for the first start.
    pub fn new_device_id() -> String {
        uuid::Uuid::new_v4().simple().to_string()
    }

    pub fn set_credential_listener(&self, listener: CredentialListener) {
        let _ = self.listener.set(listener);
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Reopens a saved account. Nothing is sent until a request needs a token.
    pub fn restore(&self, saved: StoredCredential) {
        let mut s = self.state();
        s.saved = Some(saved);
        s.grant = None;
    }

    pub fn username(&self) -> Option<String> {
        self.state().saved.as_ref().map(|c| c.username.clone())
    }

    pub fn signed_in(&self) -> bool {
        self.state().saved.is_some()
    }

    /// Starts signing in with an email address. Spotify emails a code to enter next.
    pub fn sign_in_with_email(&self, email: &str) -> Result<SignIn> {
        let email = email.trim();
        if !email.contains('@') || email.chars().any(char::is_whitespace) {
            return Err(Error::Refused(
                "Enter the email address of your Spotify account".into(),
            ));
        }
        let mut s = self.state();
        s.pending = None;
        let client = self.client(&mut s)?.for_host(LOGIN5_HOST)?.to_owned();
        let step = login5::email(&self.http, &client, &self.device_id, email)?;
        self.settle(&mut s, step)
    }

    /// Sends the code Spotify emailed.
    pub fn enter_code(&self, code: &str) -> Result<SignIn> {
        let mut s = self.state();
        let attempt = s
            .pending
            .take()
            .ok_or_else(|| Error::Refused("Start signing in again".into()))?;
        let client = self.client(&mut s)?.for_host(LOGIN5_HOST)?.to_owned();
        let step = attempt.answer(&self.http, &client, &self.device_id, code)?;
        self.settle(&mut s, step)
    }

    pub fn sign_out(&self) {
        let mut s = self.state();
        s.grant = None;
        s.saved = None;
        s.pending = None;
        drop(s);
        if let Some(listener) = self.listener.get() {
            listener(None);
        }
    }

    fn settle(&self, s: &mut State, step: Step) -> Result<SignIn> {
        match step {
            Step::Done(grant) => {
                let credential = grant
                    .credential
                    .clone()
                    .ok_or_else(|| Error::Protocol("sign-in sent no stored credential".into()))?;
                let username = credential.username.clone();
                self.keep(s, grant);
                Ok(SignIn::Done { username })
            }
            Step::NeedsCode { length, attempt } => {
                s.pending = Some(attempt);
                Ok(SignIn::NeedsCode(CodeRequest { length }))
            }
        }
    }

    /// Keeps a new access token, and its stored credential if Spotify sent a new one.
    fn keep(&self, s: &mut State, grant: Grant) {
        if let Some(credential) = &grant.credential
            && s.saved.as_ref() != Some(credential)
        {
            s.saved = Some(credential.clone());
            if let Some(listener) = self.listener.get() {
                listener(Some(credential));
            }
        }
        s.grant = Some(grant);
    }

    fn client<'s>(&self, s: &'s mut State) -> Result<&'s ClientToken> {
        if !s.client.as_ref().is_some_and(ClientToken::valid) {
            s.client = Some(client_token::fetch(&self.http, &self.device_id)?);
        }
        Ok(s.client.as_ref().expect("set above"))
    }

    /// The client token and access token for a request to `host`, renewing either as needed.
    /// `rejected` names tokens a server just refused, which are asked for again.
    fn tokens(&self, host: &str, rejected: Option<&(String, String)>) -> Result<(String, String)> {
        let mut s = self.state();
        if let Some((client, access)) = rejected {
            if s.client.as_ref().is_some_and(|c| &c.token == client) {
                s.client = None;
            }
            if s.grant.as_ref().is_some_and(|g| &g.access_token == access) {
                s.grant = None;
            }
        }
        let client = self.client(&mut s)?.for_host(host)?.to_owned();
        if !s.grant.as_ref().is_some_and(Grant::valid) {
            let saved = s.saved.clone().ok_or(Error::SignInRequired)?;
            let login = self.client(&mut s)?.for_host(LOGIN5_HOST)?.to_owned();
            let grant = match login5::restore(&self.http, &login, &self.device_id, &saved) {
                Err(Error::SignInRequired) => {
                    s.saved = None;
                    drop(s);
                    if let Some(listener) = self.listener.get() {
                        listener(None);
                    }
                    return Err(Error::SignInRequired);
                }
                other => other?,
            };
            self.keep(&mut s, grant);
        }
        let access = s.grant.as_ref().expect("set above").access_token.clone();
        Ok((client, access))
    }

    /// Sends a request to Spotify's web gateway and returns the reply's bytes. On a 401 the
    /// tokens are renewed and the request sent once more.
    pub(crate) fn spclient(
        &self,
        method: &str,
        path: &str,
        accept: &str,
        body: Option<&[u8]>,
    ) -> Result<Vec<u8>> {
        let url = format!("{SPCLIENT}{path}");
        let mut rejected = None;
        for _ in 0..2 {
            let (client, access) = self.tokens(SPCLIENT_HOST, rejected.as_ref())?;
            let bearer = format!("Bearer {access}");
            let mut headers = vec![
                ("Authorization", bearer.as_str()),
                ("client-token", client.as_str()),
                ("Accept", accept),
                ("Spotify-App-Version", android::VERSION),
                ("X-Client-Id", android::CLIENT_ID),
                ("App-Platform", android::PLATFORM),
                ("User-Agent", android::USER_AGENT),
                ("Accept-Language", "en"),
                ("x-accept-list-items", "audio-track"),
            ];
            if body.is_some() {
                headers.push(("Content-Type", accept));
            }
            let reply = self.http.raw(method, &url, &headers, body)?;
            match reply.status {
                200..=299 => return Ok(reply.body),
                401 => rejected = Some((client, access)),
                404 => return Err(Error::Status { status: 404 }),
                429 => return Err(Error::RateLimited(reply.retry_after)),
                status => return Err(Error::Status { status }),
            }
        }
        Err(Error::SignInRequired)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[test]
    fn a_restored_account_is_signed_in_until_signed_out() {
        let session = Session::new(Session::new_device_id());
        let told = Arc::new(AtomicUsize::new(0));
        let counter = told.clone();
        session.set_credential_listener(Box::new(move |c| {
            assert!(c.is_none());
            counter.fetch_add(1, Ordering::Relaxed);
        }));
        assert!(!session.signed_in());
        session.restore(StoredCredential {
            username: "user1".into(),
            data: b"secret".to_vec(),
        });
        assert_eq!(session.username().as_deref(), Some("user1"));
        session.sign_out();
        assert!(!session.signed_in());
        assert_eq!(told.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn a_code_without_a_sign_in_asks_to_start_again() {
        let session = Session::new("dev".into());
        assert!(matches!(
            session.enter_code("123456"),
            Err(Error::Refused(_))
        ));
        assert!(matches!(
            session.sign_in_with_email("not an email"),
            Err(Error::Refused(_))
        ));
    }

    #[test]
    fn device_ids_are_random_hex() {
        let a = Session::new_device_id();
        assert_eq!(a.len(), 32);
        assert!(a.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_ne!(a, Session::new_device_id());
    }
}
