//! Spotify URIs, ids and image addresses.

const BASE62: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";

/// `spotify:track:<22 base-62 characters>` and the like, or `None` for anything else. Also
/// takes `open.spotify.com` links and old `spotify:user:x:playlist:y` URIs.
pub fn canonical(value: &str) -> Option<String> {
    let value = value.trim();
    let (kind, id) = if let Some(rest) = value
        .strip_prefix("https://open.spotify.com/")
        .or_else(|| value.strip_prefix("http://open.spotify.com/"))
    {
        let rest = rest.split(['?', '#']).next()?;
        let mut parts = rest
            .split('/')
            .filter(|p| !p.is_empty() && !p.starts_with("intl-"));
        (parts.next()?, parts.next()?)
    } else {
        let pieces: Vec<&str> = value.split(':').collect();
        match pieces.as_slice() {
            ["spotify", kind, id] => (*kind, *id),
            ["spotify", "user", _, "playlist", id] => ("playlist", *id),
            _ => return None,
        }
    };
    if !matches!(kind, "track" | "album" | "artist" | "playlist")
        || !(21..=22).contains(&id.len())
        || !id.bytes().all(|b| BASE62.contains(&b))
    {
        return None;
    }
    Some(format!("spotify:{kind}:{id}"))
}

/// The URI for a 16-byte id ("gid") as metadata replies give them.
pub fn from_gid(kind: &str, gid: &[u8]) -> Option<String> {
    if gid.len() != 16 {
        return None;
    }
    let mut value = u128::from_be_bytes(gid.try_into().ok()?);
    let mut text = Vec::with_capacity(22);
    while value > 0 {
        text.push(BASE62[(value % 62) as usize]);
        value /= 62;
    }
    while text.len() < 22 {
        text.push(b'0');
    }
    text.reverse();
    Some(format!("spotify:{kind}:{}", String::from_utf8(text).ok()?))
}

/// The id after the last colon.
pub fn id(uri: &str) -> &str {
    uri.rsplit(':').next().unwrap_or(uri)
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A cover from a 20-byte image id.
pub fn image_from_id(id: &[u8]) -> Option<String> {
    (id.len() == 20).then(|| format!("https://i.scdn.co/image/{}", hex(id)))
}

/// A cover from `spotify:image:<hex>` or an address on Spotify's own image servers. Anything
/// else is refused, so a reply can't point the app at another site.
pub fn image(value: &str) -> Option<String> {
    if let Some(hex) = value.strip_prefix("spotify:image:")
        && hex.len() == 40
        && hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Some(format!(
            "https://i.scdn.co/image/{}",
            hex.to_ascii_lowercase()
        ));
    }
    let rest = value.strip_prefix("https://")?;
    let host = rest.split('/').next()?;
    let ok = host == "i.scdn.co"
        || host == "mosaic.scdn.co"
        || host == "seeded-session-images.scdn.co"
        || host.ends_with(".spotifycdn.com");
    ok.then(|| value.to_string())
}

/// The cover Spotify shows for a playlist without its own picture: the first four different
/// album covers in a grid, or the first cover when there are fewer.
pub fn mosaic<'a>(covers: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let mut distinct: Vec<&str> = Vec::new();
    for cover in covers {
        if !distinct.contains(&cover) {
            distinct.push(cover);
        }
    }
    let ids: Vec<&str> = distinct
        .iter()
        .filter_map(|c| c.strip_prefix("https://i.scdn.co/image/"))
        .filter(|id| id.len() == 40 && id.bytes().all(|b| b.is_ascii_hexdigit()))
        .take(4)
        .collect();
    if ids.len() == 4 {
        return Some(format!("https://mosaic.scdn.co/640/{}", ids.concat()));
    }
    distinct.first().map(|c| c.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mosaic_takes_four_different_covers() {
        let cover = |n: u8| format!("https://i.scdn.co/image/{}", format!("{n:x}").repeat(40));
        let covers = [cover(1), cover(1), cover(2), cover(3), cover(4), cover(5)];
        assert_eq!(
            mosaic(covers.iter().map(String::as_str)),
            Some(format!(
                "https://mosaic.scdn.co/640/{}{}{}{}",
                "1".repeat(40),
                "2".repeat(40),
                "3".repeat(40),
                "4".repeat(40)
            ))
        );
        let two = [cover(1), cover(2)];
        assert_eq!(mosaic(two.iter().map(String::as_str)), Some(cover(1)));
        assert_eq!(mosaic([]), None);
    }

    #[test]
    fn reads_uris_and_links() {
        assert_eq!(
            canonical("spotify:track:4uLU6hMCjMI75M1A2tKUQC").as_deref(),
            Some("spotify:track:4uLU6hMCjMI75M1A2tKUQC")
        );
        assert_eq!(
            canonical("https://open.spotify.com/intl-de/playlist/37i9dQZF1DXcBWIGoYBM5M?si=x")
                .as_deref(),
            Some("spotify:playlist:37i9dQZF1DXcBWIGoYBM5M")
        );
        assert_eq!(
            canonical("spotify:user:bob:playlist:37i9dQZF1DXcBWIGoYBM5M").as_deref(),
            Some("spotify:playlist:37i9dQZF1DXcBWIGoYBM5M")
        );
        assert_eq!(canonical("spotify:show:4uLU6hMCjMI75M1A2tKUQC"), None);
        assert_eq!(canonical("spotify:track:bad!"), None);
    }

    #[test]
    fn turns_gids_into_uris() {
        // The gid of spotify:track:4uLU6hMCjMI75M1A2tKUQC.
        let gid = [
            0xa1, 0x87, 0x31, 0x19, 0x21, 0x2b, 0x44, 0x09, 0x9b, 0xf5, 0x6b, 0x2c, 0x0e, 0x62,
            0x83, 0xfa,
        ];
        let uri = from_gid("track", &gid).unwrap();
        assert!(uri.starts_with("spotify:track:"));
        assert_eq!(id(&uri).len(), 22);
        assert_eq!(from_gid("track", &[1, 2]), None);
        // Round trip through base 62.
        let back = id(&uri).bytes().fold(0u128, |acc, b| {
            acc * 62 + BASE62.iter().position(|&c| c == b).unwrap() as u128
        });
        assert_eq!(back.to_be_bytes(), gid);
    }

    #[test]
    fn only_trusts_spotify_image_hosts() {
        assert_eq!(
            image("spotify:image:ab67616d0000b273aaaaaaaaaaaaaaaaaaaaaaaa").as_deref(),
            Some("https://i.scdn.co/image/ab67616d0000b273aaaaaaaaaaaaaaaaaaaaaaaa")
        );
        assert!(image("https://mosaic.scdn.co/640/abc").is_some());
        assert_eq!(image("https://evil.example/x.jpg"), None);
        assert_eq!(image("http://i.scdn.co/image/x"), None);
    }
}
