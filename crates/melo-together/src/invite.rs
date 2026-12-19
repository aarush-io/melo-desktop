//! Room links, in and out.
//!
//! A room's web link is its server's own invite page, `https://<server>/invite/<CODE>`, which
//! opens `melo://together/<CODE>?server=<server>` in the app. A pasted link of either shape, or
//! a bare code, reads back here. These are the same links Melo for Android makes and reads.

use serde::{Deserialize, Serialize};

pub const SCHEME: &str = "melo";
pub const HOST: &str = "together";
pub const CODE_LENGTH: usize = 6;

/// A room to join: its code, and the server it lives on when that is not this device's own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomInvite {
    pub code: String,
    pub server: Option<String>,
}

/// Reads `melo://together/<CODE>?server=…`, `https://<server>/invite/<CODE>` or a bare code,
/// forgiving spaces, dashes and lower case.
pub fn parse(value: &str) -> Option<RoomInvite> {
    let text = value.trim();
    if text.is_empty() {
        return None;
    }
    if let Some(code) = clean_code(text) {
        return Some(RoomInvite { code, server: None });
    }
    let (scheme, rest) = text.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    let (before_fragment, _) = rest.split_once('#').unwrap_or((rest, ""));
    let (path_part, query) = before_fragment
        .split_once('?')
        .unwrap_or((before_fragment, ""));
    let (authority, path) = match path_part.find('/') {
        Some(i) => (&path_part[..i], &path_part[i..]),
        None => (path_part, ""),
    };
    let server = query_param(query, "server").and_then(|s| sanitize_server(&s));
    if scheme == SCHEME && authority.eq_ignore_ascii_case(HOST) {
        let candidate = path.trim_matches('/');
        let code = if candidate.is_empty() {
            clean_code(&query_param(query, "code")?)?
        } else {
            clean_code(candidate)?
        };
        return Some(RoomInvite { code, server });
    }
    if scheme == "https" || scheme == "http" {
        let code = path
            .strip_prefix("/invite/")
            .map(|c| c.trim_end_matches('/'))?;
        if code.len() != CODE_LENGTH || !code.chars().all(|c| c.is_ascii_alphanumeric()) {
            return None;
        }
        let origin = sanitize_server(&format!("{scheme}://{authority}"))?;
        return Some(RoomInvite {
            code: code.to_ascii_uppercase(),
            server: Some(server.unwrap_or(origin)),
        });
    }
    None
}

/// The web link for a room on `server`: the server's own invite page.
pub fn web_url(code: &str, server: &str) -> String {
    format!(
        "{}/invite/{}",
        server.trim_end_matches('/'),
        code.to_ascii_uppercase()
    )
}

/// The in-app link, as a QR code carries it.
pub fn app_url(code: &str, server: &str) -> String {
    format!(
        "{SCHEME}://{HOST}/{}?server={}",
        code.to_ascii_uppercase(),
        encode(server.trim_end_matches('/'))
    )
}

/// An http(s) origin with a host and nothing after it, or `None`.
pub fn sanitize_server(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let (scheme, authority) = if lower.starts_with("https://") {
        ("https", &trimmed[8..])
    } else if lower.starts_with("http://") {
        ("http", &trimmed[7..])
    } else if trimmed.contains("://") {
        return None;
    } else {
        ("https", trimmed)
    };
    let valid = !authority.is_empty()
        && !authority.starts_with(':')
        && !authority.contains(['/', '?', '#', '@', ' '])
        && authority
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']' | '_'));
    valid.then(|| format!("{scheme}://{authority}"))
}

fn clean_code(raw: &str) -> Option<String> {
    if raw.len() > CODE_LENGTH + 4 {
        return None;
    }
    if !raw
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == ' ' || c == '-')
    {
        return None;
    }
    let cleaned: String = raw
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    (cleaned.len() == CODE_LENGTH).then_some(cleaned)
}

fn query_param(query: &str, name: &str) -> Option<String> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| decode(v))
}

fn decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
                match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    Some(b) => {
                        out.push(b);
                        i += 3;
                        continue;
                    }
                    None => out.push(b'%'),
                }
            }
            b'+' => out.push(b' '),
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| value.to_string())
}

fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'*') {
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
    fn a_bare_code_is_forgiven_its_spaces_dashes_and_case() {
        assert_eq!(parse(" abc-123 ").unwrap().code, "ABC123");
        assert_eq!(parse("abc 123").unwrap().server, None);
        assert!(parse("abc12").is_none());
        assert!(parse("abc!23").is_none());
    }

    #[test]
    fn app_and_web_links_read_back() {
        let link = app_url("abc123", "https://melo-together.onrender.com/");
        assert_eq!(
            link,
            "melo://together/ABC123?server=https%3A%2F%2Fmelo-together.onrender.com"
        );
        assert_eq!(
            parse(&link),
            Some(RoomInvite {
                code: "ABC123".into(),
                server: Some("https://melo-together.onrender.com".into())
            })
        );
        let web = web_url("abc123", "https://rooms.example.org");
        assert_eq!(web, "https://rooms.example.org/invite/ABC123");
        assert_eq!(
            parse(&web).unwrap().server.as_deref(),
            Some("https://rooms.example.org")
        );
        assert_eq!(parse("melo://together?code=xyz789").unwrap().code, "XYZ789");
        assert!(parse("https://example.org/other/ABC123").is_none());
        assert!(parse("ftp://together/ABC123").is_none());
    }

    #[test]
    fn a_server_is_an_origin_and_nothing_more() {
        assert_eq!(
            sanitize_server("rooms.example.org/").as_deref(),
            Some("https://rooms.example.org")
        );
        assert_eq!(
            sanitize_server("HTTP://192.168.1.4:8000").as_deref(),
            Some("http://192.168.1.4:8000")
        );
        assert!(sanitize_server("https://example.org/path").is_none());
        assert!(sanitize_server("https://user@example.org").is_none());
        assert!(sanitize_server("ws://example.org").is_none());
        assert!(sanitize_server("   ").is_none());
    }
}
