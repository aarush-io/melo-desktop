//! Changing the account's own playlists: the requests YouTube Music's web app sends, and what
//! its answers mean. Nothing here is ever sent twice. When no answer comes, the playlist is
//! read to see whether the change arrived.

use melo_models::{YouTubePlaylistChoice, YouTubePrivacy};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::parse::{collect, text, thumbnail};
use crate::{Auth, Error, Result, YouTube};

/// A song's place in a playlist. The same song can be in it twice; `set_video_id` tells the
/// two apart.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub playlist_id: String,
    pub video_id: String,
    pub set_video_id: String,
}

/// A playlist that was made, and whether the song it was made for is in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Made {
    pub playlist_id: String,
    /// `None` when there was no song to add.
    pub added: Option<bool>,
}

/// How many parts of a long playlist are read to look for a song.
const LOOK_PARTS: usize = 100;

fn privacy_status(p: YouTubePrivacy) -> &'static str {
    match p {
        YouTubePrivacy::Private => "PRIVATE",
        YouTubePrivacy::Unlisted => "UNLISTED",
        YouTubePrivacy::Public => "PUBLIC",
    }
}

/// An edit's answer says in its status whether it was done, with HTTP 200 either way.
fn done(answer: &Value) -> Result<()> {
    match answer["status"].as_str() {
        Some(s) if s.contains("SUCCEEDED") => Ok(()),
        other => Err(Error::Refused(
            other.unwrap_or("no status in the answer").to_string(),
        )),
    }
}

/// The new row's own id, needed to take the song out again.
fn added_entry(answer: &Value) -> Option<String> {
    let mut added = Vec::new();
    collect(answer, "playlistEditVideoAddedResultData", &mut added);
    added
        .iter()
        .find_map(|a| a["setVideoId"].as_str())
        .map(str::to_string)
}

/// The playlists a song can be added to, as YouTube Music orders them: last used first.
fn choices(answer: &Value) -> Vec<YouTubePlaylistChoice> {
    let mut found = Vec::new();
    collect(answer, "playlistAddToOptionRenderer", &mut found);
    found
        .into_iter()
        .filter_map(|p| {
            let playlist_id = p["playlistId"].as_str()?;
            // Liked songs and "Watch later" are lists of another kind.
            if matches!(playlist_id, "LM" | "LL" | "WL" | "SE") {
                return None;
            }
            Some(YouTubePlaylistChoice {
                playlist_id: playlist_id.to_string(),
                title: text(&p["title"])?,
                subtitle: text(&p["shortBylineText"]),
                thumbnail: thumbnail(&p["thumbnail"]),
                has_song: matches!(p["containsSelectedVideos"].as_str(), Some("ALL" | "SOME")),
            })
        })
        .collect()
}

/// Whether an error leaves it open if the change was made.
fn unsure(e: &Error) -> bool {
    matches!(e, Error::Network(_) | Error::Io(_) | Error::Status(500..))
}

impl YouTube {
    fn edit(&self, auth: &Auth, playlist_id: &str, action: Value) -> Result<Value> {
        let answer = self.with_client_as(Some(auth), |c| {
            c.call(
                "browse/edit_playlist",
                "",
                json!({ "playlistId": playlist_id, "actions": [action] }),
            )
        })?;
        done(&answer)?;
        Ok(answer)
    }

    /// The account's playlists, with a mark on those that already have `video_id`.
    pub fn playlist_choices(
        &self,
        auth: &Auth,
        video_id: &str,
    ) -> Result<Vec<YouTubePlaylistChoice>> {
        let answer = self.with_client_as(Some(auth), |c| {
            c.call(
                "playlist/get_add_to_playlist",
                "",
                json!({ "videoIds": [video_id] }),
            )
        })?;
        Ok(choices(&answer))
    }

    /// Adds a song to the end of a playlist, even if it is there already. Gives the new row's
    /// id when YouTube Music says it.
    pub fn add_to_playlist(
        &self,
        auth: &Auth,
        playlist_id: &str,
        video_id: &str,
    ) -> Result<Option<String>> {
        // Read first: with this, a lost answer can be told from a lost request.
        let had = self
            .playlist_choices(auth, video_id)
            .ok()
            .and_then(|c| c.into_iter().find(|p| p.playlist_id == playlist_id))
            .map(|p| p.has_song);
        let sent = self.edit(
            auth,
            playlist_id,
            json!({
                "action": "ACTION_ADD_VIDEO",
                "addedVideoId": video_id,
                // The listener was asked already when the song is there.
                "dedupeOption": "DEDUPE_OPTION_SKIP",
            }),
        );
        match sent {
            Ok(answer) => Ok(added_entry(&answer)),
            Err(e) if unsure(&e) && had == Some(false) => {
                let now = self.playlist_choices(auth, video_id).unwrap_or_default();
                if now
                    .iter()
                    .any(|p| p.playlist_id == playlist_id && p.has_song)
                {
                    Ok(None)
                } else {
                    Err(e)
                }
            }
            Err(e) => Err(e),
        }
    }

    /// Takes one row out of a playlist.
    pub fn remove_from_playlist(&self, auth: &Auth, entry: &Entry) -> Result<()> {
        let sent = self.edit(
            auth,
            &entry.playlist_id,
            json!({
                "action": "ACTION_REMOVE_VIDEO",
                "setVideoId": entry.set_video_id,
                "removedVideoId": entry.video_id,
            }),
        );
        match sent {
            Ok(_) => Ok(()),
            Err(e) if unsure(&e) => match self.has_entry(auth, entry) {
                Ok(false) => Ok(()),
                _ => Err(e),
            },
            Err(e) => Err(e),
        }
    }

    /// Whether a playlist still has the row.
    fn has_entry(&self, auth: &Auth, entry: &Entry) -> Result<bool> {
        let id = format!("VL{}", entry.playlist_id);
        let mut root = self.with_client_as(Some(auth), |c| c.browse(&id, None))?;
        for _ in 0..LOOK_PARTS {
            let mut rows = Vec::new();
            collect(&root, "playlistItemData", &mut rows);
            if rows
                .iter()
                .any(|r| r["playlistSetVideoId"].as_str() == Some(&entry.set_video_id))
            {
                return Ok(true);
            }
            let Some(token) = crate::parse::page(&root, &id)
                .shelves
                .iter()
                .find_map(|s| s.continuation.clone())
                .or_else(|| crate::parse::more(&root).continuation)
            else {
                return Ok(false);
            };
            root = self.with_client_as(Some(auth), |c| c.more("browse", &token))?;
        }
        Err(Error::Parse(
            "the playlist is too long to look through".into(),
        ))
    }

    pub fn rename_playlist(&self, auth: &Auth, playlist_id: &str, name: &str) -> Result<()> {
        let sent = self.edit(
            auth,
            playlist_id,
            json!({ "action": "ACTION_SET_PLAYLIST_NAME", "playlistName": name }),
        );
        match sent {
            Ok(_) => Ok(()),
            Err(e) if unsure(&e) => match self.playlist_name(auth, playlist_id) {
                Ok(Some(now)) if now == name => Ok(()),
                _ => Err(e),
            },
            Err(e) => Err(e),
        }
    }

    fn playlist_name(&self, auth: &Auth, playlist_id: &str) -> Result<Option<String>> {
        let id = format!("VL{playlist_id}");
        let root = self.with_client_as(Some(auth), |c| c.browse(&id, None))?;
        Ok(crate::parse::page(&root, &id).header.map(|h| h.title))
    }

    pub fn delete_playlist(&self, auth: &Auth, playlist_id: &str) -> Result<()> {
        let sent = self.with_client_as(Some(auth), |c| {
            c.call("playlist/delete", "", json!({ "playlistId": playlist_id }))
        });
        match sent {
            Ok(_) => Ok(()),
            // Gone means the first try arrived.
            Err(e) if unsure(&e) => match self.playlist_name(auth, playlist_id) {
                Err(Error::Status(404)) => Ok(()),
                _ => Err(e),
            },
            Err(e) => Err(e),
        }
    }

    /// Makes a playlist and puts `video_id` in it. The two are sent apart, so a playlist that
    /// was made without its song can be told from one that wasn't made.
    pub fn create_playlist(
        &self,
        auth: &Auth,
        name: &str,
        privacy: YouTubePrivacy,
        video_id: Option<&str>,
    ) -> Result<Made> {
        let answer = self.with_client_as(Some(auth), |c| {
            c.call(
                "playlist/create",
                "",
                json!({
                    "title": name,
                    "description": "",
                    "privacyStatus": privacy_status(privacy),
                }),
            )
        })?;
        let playlist_id = answer["playlistId"]
            .as_str()
            .ok_or_else(|| Error::Refused("no playlist in the answer".into()))?
            .to_string();
        let added = video_id.map(|v| {
            self.edit(
                auth,
                &playlist_id,
                json!({
                    "action": "ACTION_ADD_VIDEO",
                    "addedVideoId": v,
                    "dedupeOption": "DEDUPE_OPTION_SKIP",
                }),
            )
            .is_ok()
        });
        Ok(Made { playlist_id, added })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edit_is_done_only_when_its_status_says_so() {
        assert!(done(&json!({ "status": "STATUS_SUCCEEDED" })).is_ok());
        assert!(matches!(
            done(&json!({ "status": "STATUS_FAILED" })),
            Err(Error::Refused(_))
        ));
        assert!(done(&json!({})).is_err());
    }

    #[test]
    fn the_new_rows_own_id_is_read() {
        let answer = json!({ "status": "STATUS_SUCCEEDED", "playlistEditResults": [
            { "playlistEditVideoAddedResultData": { "videoId": "aaaaaaaaaaa", "setVideoId": "S1" } }
        ] });
        assert_eq!(added_entry(&answer).as_deref(), Some("S1"));
        assert_eq!(added_entry(&json!({})), None);
    }

    #[test]
    fn the_picker_keeps_the_order_and_marks_the_song() {
        let option = |id: &str, name: &str, has: &str| {
            json!({ "playlistAddToOptionRenderer": {
                "playlistId": id, "title": { "runs": [{ "text": name }] }, "containsSelectedVideos": has
            } })
        };
        let answer = json!({ "contents": [{ "addToPlaylistRenderer": { "playlists": [
            option("LM", "Liked Music", "NONE"),
            option("PLb", "Second", "ALL"),
            option("PLa", "First", "NONE"),
        ] } }] });
        let found = choices(&answer);
        let seen: Vec<_> = found
            .iter()
            .map(|c| (c.playlist_id.as_str(), c.has_song))
            .collect();
        assert_eq!(seen, [("PLb", true), ("PLa", false)]);
    }

    #[test]
    fn only_a_missing_answer_leaves_it_open() {
        assert!(unsure(&Error::Network("timeout".into())));
        assert!(unsure(&Error::Status(502)));
        assert!(!unsure(&Error::Status(403)));
        assert!(!unsure(&Error::Refused("x".into())));
    }
}
