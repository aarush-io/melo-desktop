//! Whether the internet can be reached, asked only after something failed to load.

use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

/// Tries to connect to YouTube Music, and nothing more. Behind a proxy a plain connection says
/// nothing, so there the answer is yes.
pub fn reachable() -> bool {
    let proxied = ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"]
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|v| !v.is_empty()));
    proxied
        || ("music.youtube.com", 443)
            .to_socket_addrs()
            .is_ok_and(|mut found| {
                found.any(|a| TcpStream::connect_timeout(&a, Duration::from_secs(3)).is_ok())
            })
}
