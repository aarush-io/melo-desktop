//! The room's WebSocket, over plain TCP or rustls with the system's certificates.

use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use rustls::{ClientConfig, ClientConnection, StreamOwned};
use rustls_platform_verifier::BuilderVerifierExt;
use tungstenite::WebSocket;
use tungstenite::client::IntoClientRequest;
use tungstenite::http::HeaderValue;

use crate::{Error, Result};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// How long a read waits before the socket thread looks at its other work.
pub(crate) const POLL: Duration = Duration::from_millis(50);

pub(crate) enum Stream {
    Plain(TcpStream),
    Tls(Box<StreamOwned<ClientConnection, TcpStream>>),
}

impl Stream {
    fn tcp(&self) -> &TcpStream {
        match self {
            Stream::Plain(s) => s,
            Stream::Tls(s) => s.get_ref(),
        }
    }
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Stream::Plain(s) => s.read(buf),
            Stream::Tls(s) => s.read(buf),
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Stream::Plain(s) => s.write(buf),
            Stream::Tls(s) => s.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Stream::Plain(s) => s.flush(),
            Stream::Tls(s) => s.flush(),
        }
    }
}

/// Why a connection failed: a refusal from the server (with its HTTP status), or anything else.
#[derive(Debug)]
pub(crate) enum ConnectError {
    Status(u16),
    Other(String),
}

/// Opens the room's socket at `url` (`ws://` or `wss://`), signed with the room token.
pub(crate) fn connect(
    url: &str,
    token: &str,
) -> std::result::Result<WebSocket<Stream>, ConnectError> {
    let other = |e: &dyn std::fmt::Display| ConnectError::Other(e.to_string());
    let (secure, rest) = if let Some(rest) = url.strip_prefix("wss://") {
        (true, rest)
    } else if let Some(rest) = url.strip_prefix("ws://") {
        (false, rest)
    } else {
        return Err(ConnectError::Other(format!("not a socket address: {url}")));
    };
    let authority = rest.split('/').next().unwrap_or_default();
    let (host, port) = split_host(authority, if secure { 443 } else { 80 });
    let tcp = open_tcp(&host, port, secure).map_err(|e| other(&e))?;
    tcp.set_nodelay(true).ok();
    tcp.set_read_timeout(Some(CONNECT_TIMEOUT)).ok();
    tcp.set_write_timeout(Some(CONNECT_TIMEOUT)).ok();
    let stream = if secure {
        let name =
            rustls::pki_types::ServerName::try_from(host.trim_matches(['[', ']']).to_string())
                .map_err(|e| other(&e))?;
        let conn = ClientConnection::new(tls_config().map_err(|e| other(&e))?, name)
            .map_err(|e| other(&e))?;
        Stream::Tls(Box::new(StreamOwned::new(conn, tcp)))
    } else {
        Stream::Plain(tcp)
    };
    let mut request = url.into_client_request().map_err(|e| other(&e))?;
    let headers = request.headers_mut();
    headers.insert(
        "Authorization",
        HeaderValue::from_str(&format!("Bearer {token}")).map_err(|e| other(&e))?,
    );
    if let Ok(agent) = HeaderValue::from_str(&melo_net::user_agent()) {
        headers.insert("User-Agent", agent);
    }
    let (socket, _) = tungstenite::client::client(request, stream).map_err(|e| match e {
        tungstenite::HandshakeError::Failure(tungstenite::Error::Http(res)) => {
            ConnectError::Status(res.status().as_u16())
        }
        other_err => other(&other_err),
    })?;
    socket.get_ref().tcp().set_read_timeout(Some(POLL)).ok();
    Ok(socket)
}

/// A read that only timed out, so the socket is fine and the thread can do other work.
pub(crate) fn timed_out(e: &tungstenite::Error) -> bool {
    matches!(e, tungstenite::Error::Io(io) if matches!(io.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut))
}

fn split_host(authority: &str, default_port: u16) -> (String, u16) {
    if let Some(end) = authority.find(']') {
        let host = authority[..=end].to_string();
        let port = authority[end + 1..]
            .strip_prefix(':')
            .and_then(|p| p.parse().ok())
            .unwrap_or(default_port);
        return (host, port);
    }
    match authority.rsplit_once(':') {
        Some((h, p)) if p.parse::<u16>().is_ok() => {
            (h.to_string(), p.parse().unwrap_or(default_port))
        }
        _ => (authority.to_string(), default_port),
    }
}

/// A TCP connection to the server, through the HTTPS proxy the system names for secure
/// connections, as offices often require.
fn open_tcp(host: &str, port: u16, secure: bool) -> Result<TcpStream> {
    if secure && let Some(proxy) = proxy_for(host) {
        let (phost, pport) = split_host(&proxy, 80);
        let mut tcp = dial(&phost, pport)?;
        tcp.set_read_timeout(Some(CONNECT_TIMEOUT)).ok();
        write!(
            tcp,
            "CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\n\r\n"
        )
        .map_err(|e| Error::Network(e.to_string()))?;
        let mut reply = Vec::new();
        let mut byte = [0u8; 1];
        while !reply.ends_with(b"\r\n\r\n") {
            if reply.len() > 8192
                || tcp
                    .read(&mut byte)
                    .map_err(|e| Error::Network(e.to_string()))?
                    == 0
            {
                return Err(Error::Network("the proxy closed the connection".into()));
            }
            reply.push(byte[0]);
        }
        let head = String::from_utf8_lossy(&reply);
        if !head.split_whitespace().nth(1).is_some_and(|s| s == "200") {
            return Err(Error::Network(format!(
                "the proxy refused: {}",
                head.lines().next().unwrap_or_default()
            )));
        }
        return Ok(tcp);
    }
    dial(host, port)
}

fn dial(host: &str, port: u16) -> Result<TcpStream> {
    let addrs = (host.trim_matches(['[', ']']), port)
        .to_socket_addrs()
        .map_err(|e| Error::Network(e.to_string()))?;
    let mut last = Error::Network(format!("{host} has no address"));
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT) {
            Ok(tcp) => return Ok(tcp),
            Err(e) => last = Error::Network(e.to_string()),
        }
    }
    Err(last)
}

fn proxy_for(host: &str) -> Option<String> {
    let proxy = ["HTTPS_PROXY", "https_proxy"]
        .iter()
        .find_map(|k| std::env::var(k).ok())
        .filter(|p| !p.trim().is_empty())?;
    let skip = ["NO_PROXY", "no_proxy"]
        .iter()
        .find_map(|k| std::env::var(k).ok())
        .unwrap_or_default();
    let bypass = skip.split(',').map(str::trim).any(|rule| {
        let rule = rule.trim_start_matches('.');
        rule == "*" || (!rule.is_empty() && (host == rule || host.ends_with(&format!(".{rule}"))))
    });
    if bypass {
        return None;
    }
    let proxy = proxy.trim();
    let proxy = proxy
        .strip_prefix("http://")
        .unwrap_or(proxy)
        .trim_end_matches('/');
    // Credentials in the address are not supported; such a proxy is skipped.
    (!proxy.contains('@')).then(|| proxy.to_string())
}

// ring is marked deprecated for lacking post-quantum key exchange; the alternative,
// aws-lc-rs, carries the OpenSSL licence, which GPL-3.0 can't take.
#[allow(deprecated)]
fn tls_config() -> std::result::Result<Arc<ClientConfig>, String> {
    static CONFIG: OnceLock<std::result::Result<Arc<ClientConfig>, String>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let provider = Arc::new(rustls::crypto::ring::default_provider());
            ClientConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .map_err(|e| e.to_string())?
                .with_platform_verifier()
                .map_err(|e| e.to_string())
                .map(|b| Arc::new(b.with_no_client_auth()))
        })
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_and_ports_split() {
        assert_eq!(split_host("example.org", 443), ("example.org".into(), 443));
        assert_eq!(split_host("127.0.0.1:8000", 80), ("127.0.0.1".into(), 8000));
        assert_eq!(split_host("[::1]:9000", 80), ("[::1]".into(), 9000));
        assert_eq!(split_host("[::1]", 80), ("[::1]".into(), 80));
    }
}
