//! People's display names, from the profile service on Spotify's web gateway. A username is
//! an id such as "ymmhpenra3yhxgsa2p11icaqy"; the display name is what Spotify shows.

use serde_json::Value;
use tracing::debug;

use crate::session::Session;

impl Session {
    /// The display name of `username`, looked up once and remembered. `None` when Spotify
    /// gives none or can't be reached; then the username is shown instead.
    pub fn display_name(&self, username: &str) -> Option<String> {
        if username.eq_ignore_ascii_case("spotify") {
            return Some("Spotify".into());
        }
        if let Some(known) = self.names().get(username) {
            return known.clone();
        }
        let path = format!(
            "/user-profile-view/v3/profile/{}?playlist_limit=0&artist_limit=0",
            crate::catalog::encode(username)
        );
        let name = match self.spclient("GET", &path, "application/json", None) {
            Ok(body) => read_name(&body),
            Err(e) => {
                // Not remembered, so it's asked again next time.
                debug!(error = %e, "could not read a Spotify display name");
                return None;
            }
        };
        self.names().insert(username.to_string(), name.clone());
        name
    }

    fn names(
        &self,
    ) -> std::sync::MutexGuard<'_, std::collections::HashMap<String, Option<String>>> {
        self.names.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn read_name(body: &[u8]) -> Option<String> {
    let value: Value = serde_json::from_slice(body).ok()?;
    let profile = value.get("profile").unwrap_or(&value);
    ["name", "display_name", "displayName"]
        .iter()
        .filter_map(|k| profile.get(*k)?.as_str())
        .map(str::trim)
        .find(|n| !n.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_is_read_from_either_shape() {
        assert_eq!(
            read_name(br#"{"uri":"spotify:user:x","name":"Aarav","image_url":""}"#).as_deref(),
            Some("Aarav")
        );
        assert_eq!(
            read_name(br#"{"profile":{"display_name":"Mira"}}"#).as_deref(),
            Some("Mira")
        );
        assert_eq!(read_name(br#"{"name":"  "}"#), None);
        assert_eq!(read_name(b"not json"), None);
    }
}
