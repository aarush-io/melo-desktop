//! `melo://` links, which open Melo at a song, a page, a search or a Melo Together room.

use serde::{Deserialize, Serialize};

/// What a `melo://` link asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MeloLink {
    /// `melo://together/<code>?server=<address>`, the same link the Android app shares.
    Together {
        code: String,
        server: Option<String>,
    },
    /// `melo://play/<video id>` or `melo://watch?v=<video id>`: play a YouTube Music song.
    Play { video_id: String },
    /// `melo://browse/<browse id>`: open a YouTube Music album, artist or playlist.
    Browse { browse_id: String },
    /// `melo://search?q=<words>`.
    Search { query: String },
}

impl MeloLink {
    /// Reads a link. `None` for anything that isn't a `melo://` link Melo understands.
    pub fn parse(link: &str) -> Option<Self> {
        let rest = link.trim().strip_prefix("melo://")?;
        let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
        let mut parts = path.trim_end_matches('/').split('/');
        let host = parts.next()?.to_ascii_lowercase();
        let arg = parts.next().map(decode).filter(|s| !s.is_empty());
        let param = |name: &str| {
            query.split('&').find_map(|pair| {
                let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
                (k == name).then(|| decode(v)).filter(|v| !v.is_empty())
            })
        };
        let token = |s: String| {
            s.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                .then_some(s)
        };
        match host.as_str() {
            "together" => Some(Self::Together {
                code: token(arg?.to_ascii_uppercase())?,
                server: param("server")
                    .filter(|s| s.starts_with("https://") || s.starts_with("http://")),
            }),
            "play" => Some(Self::Play {
                video_id: token(arg?)?,
            }),
            "watch" => Some(Self::Play {
                video_id: token(param("v")?)?,
            }),
            "browse" => Some(Self::Browse {
                browse_id: token(arg?)?,
            }),
            "search" => Some(Self::Search {
                query: param("q").or(arg)?,
            }),
            _ => None,
        }
    }
}

/// Undoes percent-encoding, and `+` for a space.
fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                match std::str::from_utf8(&bytes[i + 1..i + 3])
                    .ok()
                    .and_then(|h| u8::from_str_radix(h, 16).ok())
                    .ok_or(())
                {
                    Ok(b) => {
                        out.push(b);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_together_links_like_android_shares_them() {
        assert_eq!(
            MeloLink::parse(
                "melo://together/ab12cd?server=https%3A%2F%2Fmelo-together.onrender.com"
            ),
            Some(MeloLink::Together {
                code: "AB12CD".into(),
                server: Some("https://melo-together.onrender.com".into())
            })
        );
        assert_eq!(
            MeloLink::parse("melo://together/XY99/"),
            Some(MeloLink::Together {
                code: "XY99".into(),
                server: None
            })
        );
    }

    #[test]
    fn reads_songs_pages_and_searches() {
        assert_eq!(
            MeloLink::parse("melo://play/dQw4w9WgXcQ"),
            Some(MeloLink::Play {
                video_id: "dQw4w9WgXcQ".into()
            })
        );
        assert_eq!(
            MeloLink::parse("melo://watch?v=dQw4w9WgXcQ&list=x"),
            Some(MeloLink::Play {
                video_id: "dQw4w9WgXcQ".into()
            })
        );
        assert_eq!(
            MeloLink::parse("melo://browse/MPREb_abc"),
            Some(MeloLink::Browse {
                browse_id: "MPREb_abc".into()
            })
        );
        assert_eq!(
            MeloLink::parse("melo://search?q=seedhe+maut%20nayaab"),
            Some(MeloLink::Search {
                query: "seedhe maut nayaab".into()
            })
        );
    }

    #[test]
    fn refuses_other_links() {
        assert_eq!(MeloLink::parse("https://example.com"), None);
        assert_eq!(MeloLink::parse("melo://unknown/x"), None);
        assert_eq!(MeloLink::parse("melo://play/<script>"), None);
        assert_eq!(
            MeloLink::parse("melo://together/AB?server=javascript:x"),
            Some(MeloLink::Together {
                code: "AB".into(),
                server: None
            })
        );
        assert_eq!(
            MeloLink::parse("melo://search?q=%"),
            Some(MeloLink::Search { query: "%".into() })
        );
    }
}
