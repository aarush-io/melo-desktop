//! Song details, the library, playlists and search, read from Spotify's web gateway. Follows
//! `protocol/04-catalog.md` and `protocol/05-library-and-playlists.md`.

use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use melo_models::{SpotifyPlaylist, SpotifySearch, SpotifySong};
use tracing::warn;

use crate::proto::{self, Proto};
use crate::session::Session;
use crate::{Error, Result, uri};

const PROTOBUF: &str = "application/x-protobuf";
const COLLECTION: &str = "application/vnd.collection-v2.spotify.proto";
const PLAYLIST_DECORATE: &str = "revision,attributes,length,owner,capabilities,status_code";
/// Extended-metadata kind of `metadata.Track`.
const TRACK_KIND: u64 = 10;
/// Songs asked about in one metadata request.
const METADATA_BATCH: usize = 100;
/// Lookups made at once when dressing a list of playlists.
const SIDE_BY_SIDE: usize = 6;
/// Songs read for a playlist's mosaic; enough to find four different albums.
const MOSAIC_SONGS: usize = 30;

impl Session {
    /// The details of these songs, in the same order. Songs Spotify has no details for are
    /// left out.
    pub fn songs(&self, uris: &[String]) -> Result<Vec<SpotifySong>> {
        let mut found = HashMap::new();
        for batch in uris.chunks(METADATA_BATCH) {
            let body = proto::message(|w| {
                for uri in batch {
                    w.message(2, |w| {
                        w.string(1, uri);
                        w.message(2, |w| {
                            w.uint(1, TRACK_KIND);
                        });
                    });
                }
            });
            let reply = self.spclient(
                "POST",
                "/extended-metadata/v0/extended-metadata",
                PROTOBUF,
                Some(&body),
            )?;
            found.extend(read_tracks(&Proto::parse(&reply)?));
        }
        Ok(uris.iter().filter_map(|u| found.remove(u)).collect())
    }

    /// Liked Songs, the most recently liked first.
    pub fn liked_songs(&self) -> Result<Vec<SpotifySong>> {
        let username = self.username().ok_or(Error::SignInRequired)?;
        let mut token = String::new();
        let mut seen_tokens = HashSet::new();
        let mut items: HashMap<String, (u64, bool)> = HashMap::new();
        loop {
            let body = proto::message(|w| {
                w.string(1, &username);
                w.string(2, "collection");
                if !token.is_empty() {
                    w.string(3, &token);
                }
                w.uint(4, 300);
            });
            let reply = Proto::parse(&self.spclient(
                "POST",
                "/collection/v2/paging",
                COLLECTION,
                Some(&body),
            )?)?;
            for item in reply.messages(1) {
                let Some(uri) = item.text(1) else { continue };
                let added = item.uint(2).unwrap_or(0);
                let removed = item.uint(3) == Some(1);
                items.insert(uri, (added, removed));
            }
            token = reply.text(2).unwrap_or_default();
            if token.is_empty() || !seen_tokens.insert(token.clone()) {
                break;
            }
        }
        let mut liked: Vec<(String, u64)> = items
            .into_iter()
            .filter(|(uri, (_, removed))| !removed && uri.starts_with("spotify:track:"))
            .map(|(uri, (added, _))| (uri, added))
            .collect();
        liked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let uris: Vec<String> = liked.into_iter().map(|(uri, _)| uri).collect();
        self.songs(&uris)
    }

    /// The playlists in the library, in the library's order, without folders.
    pub fn playlists(&self) -> Result<Vec<SpotifyPlaylist>> {
        let username = self.username().ok_or(Error::SignInRequired)?;
        let mut playlists = Vec::new();
        let mut from = 0usize;
        loop {
            let path = format!(
                "/playlist/v2/user/{}/rootlist?decorate={PLAYLIST_DECORATE}&from={from}&length=300",
                encode(&username)
            );
            let reply = Proto::parse(&self.spclient("GET", &path, PROTOBUF, None)?)?;
            let page = read_rootlist(&reply);
            let total = reply.uint(2).unwrap_or(0) as usize;
            let contents = reply.message(5);
            let count = contents.as_ref().map_or(0, |c| c.all_bytes(3).count());
            let truncated = contents.as_ref().and_then(|c| c.uint(2)) == Some(1);
            playlists.extend(page);
            from += count;
            if count == 0 || !(truncated || from < total) {
                break;
            }
        }
        self.dress(&mut playlists);
        Ok(playlists)
    }

    /// Puts owners' display names in place of their usernames, and gives each playlist
    /// without its own picture the mosaic of its first covers, as Spotify does. Looked up side
    /// by side, a few at a time.
    fn dress(&self, playlists: &mut [SpotifyPlaylist]) {
        let mut owners: Vec<String> = playlists.iter().filter_map(|p| p.owner.clone()).collect();
        owners.sort();
        owners.dedup();
        let names: HashMap<String, String> = std::thread::scope(|scope| {
            owners
                .chunks(SIDE_BY_SIDE)
                .flat_map(|chunk| {
                    let jobs: Vec<_> = chunk
                        .iter()
                        .map(|o| scope.spawn(move || (o.clone(), self.display_name(o))))
                        .collect();
                    jobs.into_iter()
                        .filter_map(|j| j.join().ok())
                        .collect::<Vec<_>>()
                })
                .filter_map(|(owner, name)| Some((owner, name?)))
                .collect()
        });
        for p in playlists.iter_mut() {
            if let Some(name) = p.owner.as_ref().and_then(|o| names.get(o)) {
                p.owner = Some(name.clone());
            }
        }

        let bare: Vec<usize> = (0..playlists.len())
            .filter(|i| playlists[*i].cover.is_none() && playlists[*i].length > 0)
            .collect();
        let covers: Vec<(usize, String)> = std::thread::scope(|scope| {
            let all: &[SpotifyPlaylist] = playlists;
            bare.chunks(SIDE_BY_SIDE)
                .flat_map(|chunk| {
                    let jobs: Vec<_> = chunk
                        .iter()
                        .map(|i| scope.spawn(move || (*i, self.mosaic(&all[*i].uri))))
                        .collect();
                    jobs.into_iter()
                        .filter_map(|j| j.join().ok())
                        .collect::<Vec<_>>()
                })
                .filter_map(|(i, cover)| Some((i, cover?)))
                .collect()
        });
        for (i, cover) in covers {
            playlists[i].cover = Some(cover);
        }
    }

    /// The mosaic of a playlist's first covers.
    fn mosaic(&self, playlist_uri: &str) -> Option<String> {
        let path = format!(
            "/playlist/v2/playlist/{}?decorate=length&from=0&length={MOSAIC_SONGS}",
            uri::id(playlist_uri)
        );
        let reply = self.spclient("GET", &path, PROTOBUF, None).ok()?;
        let reply = Proto::parse(&reply).ok()?;
        let uris: Vec<String> = reply
            .message(5)
            .map(|c| c.messages(3).iter().filter_map(|i| i.text(1)).collect())
            .unwrap_or_default();
        let uris: Vec<String> = uris
            .into_iter()
            .filter(|u| u.starts_with("spotify:track:"))
            .collect();
        let songs = self.songs(&uris).ok()?;
        uri::mosaic(songs.iter().filter_map(|s| s.cover.as_deref()))
    }

    /// A playlist's details and its songs, in order, duplicates kept, up to `limit` songs.
    pub fn playlist(
        &self,
        playlist_uri: &str,
        limit: usize,
    ) -> Result<(SpotifyPlaylist, Vec<SpotifySong>)> {
        let canonical = uri::canonical(playlist_uri)
            .filter(|u| u.starts_with("spotify:playlist:"))
            .ok_or_else(|| Error::Refused("That isn't a Spotify playlist".into()))?;
        let id = uri::id(&canonical).to_string();
        let mut uris = Vec::new();
        let mut details = None;
        loop {
            let path = format!(
                "/playlist/v2/playlist/{id}?decorate={PLAYLIST_DECORATE}&from={}&length=100",
                uris.len()
            );
            let reply = Proto::parse(&self.spclient("GET", &path, PROTOBUF, None)?)?;
            let total = reply.uint(2).unwrap_or(0) as usize;
            if details.is_none() {
                details = Some(read_playlist_details(&canonical, &reply, total));
            }
            let page: Vec<String> = reply
                .message(5)
                .map(|c| c.messages(3).iter().filter_map(|i| i.text(1)).collect())
                .unwrap_or_default();
            if page.is_empty() {
                break;
            }
            uris.extend(page);
            if uris.len() >= total.min(limit) {
                break;
            }
        }
        uris.truncate(limit);
        uris.retain(|u| u.starts_with("spotify:track:"));
        let songs = self.songs(&uris)?;
        let mut details = details.unwrap_or_else(|| SpotifyPlaylist {
            uri: canonical,
            ..SpotifyPlaylist::default()
        });
        if details.cover.is_none() {
            details.cover = uri::mosaic(songs.iter().filter_map(|s| s.cover.as_deref()));
        }
        if let Some(name) = details.owner.as_deref().and_then(|o| self.display_name(o)) {
            details.owner = Some(name);
        }
        Ok((details, songs))
    }

    /// Songs and playlists matching `query`.
    pub fn search(&self, query: &str) -> Result<SpotifySearch> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(SpotifySearch::default());
        }
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        let path = format!(
            "/searchview/v3/search?query={}&locale=en&entity_types=track,playlist&limit=20&page_token=&album_states=live,prerelease&request_id={}&timestamp={timestamp}",
            encode(query),
            uuid::Uuid::new_v4()
        );
        let reply = Proto::parse(&self.spclient("GET", &path, "application/protobuf", None)?)?;
        let mut found = read_search(&reply);
        // Search gives names and artists but not albums or exact lengths, so the songs are
        // looked up for their full details, keeping search's order.
        let uris: Vec<String> = found.songs.iter().map(|s| s.uri.clone()).collect();
        match self.songs(&uris) {
            Ok(full) if !full.is_empty() => found.songs = full,
            Ok(_) => {}
            Err(e) => warn!(error = %e, "could not read the details of Spotify search results"),
        }
        Ok(found)
    }
}

/// The songs in an extended-metadata reply, by URI.
fn read_tracks(reply: &Proto) -> HashMap<String, SpotifySong> {
    let mut songs = HashMap::new();
    for array in reply.messages(2) {
        if !ok_status(array.message(1).as_ref()) {
            continue;
        }
        for entity in array.messages(3) {
            if !ok_status(entity.message(1).as_ref()) {
                continue;
            }
            let Some(uri) = entity.text(2) else { continue };
            let Some(track) = entity.message(3).and_then(|any| any.message(2)) else {
                continue;
            };
            if let Some(song) = read_track(&uri, &track) {
                songs.insert(uri, song);
            }
        }
    }
    songs
}

fn ok_status(header: Option<&Proto>) -> bool {
    header.is_none_or(|h| matches!(h.uint(1), None | Some(0) | Some(200)))
}

/// A `metadata.Track`.
fn read_track(uri: &str, track: &Proto) -> Option<SpotifySong> {
    let title = track.text(2).filter(|t| !t.is_empty())?;
    let album = track.message(3);
    let artists = track
        .messages(4)
        .iter()
        .filter_map(|a| a.text(2))
        .filter(|a| !a.is_empty())
        .collect();
    let isrc = track
        .messages(10)
        .iter()
        .find(|id| id.text(1).is_some_and(|t| t.eq_ignore_ascii_case("isrc")))
        .and_then(|id| id.text(2));
    Some(SpotifySong {
        uri: uri.to_string(),
        title,
        artists,
        album: album
            .as_ref()
            .and_then(|a| a.text(2))
            .filter(|a| !a.is_empty()),
        album_uri: album
            .as_ref()
            .and_then(|a| a.bytes(1))
            .and_then(|gid| uri::from_gid("album", gid)),
        duration_ms: track
            .sint(7)
            .and_then(|d| u64::try_from(d).ok())
            .unwrap_or(0),
        cover: album.as_ref().and_then(album_cover),
        explicit: track.uint(9) == Some(1),
        isrc,
    })
}

/// The largest cover of a `metadata.Album`, from its cover group or its covers.
fn album_cover(album: &Proto) -> Option<String> {
    let mut images = album.message(17).map(|g| g.messages(1)).unwrap_or_default();
    if images.is_empty() {
        images = album.messages(9);
    }
    images
        .iter()
        .max_by_key(|i| (i.uint(3).unwrap_or(0), i.uint(2).unwrap_or(0)))
        .and_then(|i| i.bytes(1))
        .and_then(uri::image_from_id)
}

fn read_rootlist(reply: &Proto) -> Vec<SpotifyPlaylist> {
    let Some(contents) = reply.message(5) else {
        return Vec::new();
    };
    let items = contents.messages(3);
    let metas = contents.messages(4);
    items
        .iter()
        .enumerate()
        .filter_map(|(i, item)| {
            let uri = item.text(1)?;
            if !uri.starts_with("spotify:playlist:") {
                // Folder markers and anything else that isn't a playlist.
                return None;
            }
            let meta = metas.get(i);
            // Deleted or forbidden playlists.
            if meta.and_then(|m| m.sint(9)).is_some_and(|s| s >= 400) {
                return None;
            }
            let attributes = meta.and_then(|m| m.message(2));
            Some(SpotifyPlaylist {
                name: attributes
                    .as_ref()
                    .and_then(|a| a.text(1))
                    .unwrap_or_else(|| "Untitled playlist".into()),
                description: attributes
                    .as_ref()
                    .and_then(|a| a.text(2))
                    .filter(|d| !d.is_empty()),
                cover: attributes.as_ref().and_then(playlist_picture),
                owner: meta.and_then(|m| m.text(5)),
                length: meta
                    .and_then(|m| m.uint(3))
                    .and_then(|l| u32::try_from(l).ok())
                    .unwrap_or(0),
                uri,
            })
        })
        .collect()
}

fn read_playlist_details(uri: &str, reply: &Proto, total: usize) -> SpotifyPlaylist {
    let attributes = reply.message(3);
    SpotifyPlaylist {
        uri: uri.to_string(),
        name: attributes
            .as_ref()
            .and_then(|a| a.text(1))
            .unwrap_or_else(|| "Untitled playlist".into()),
        description: attributes
            .as_ref()
            .and_then(|a| a.text(2))
            .filter(|d| !d.is_empty()),
        cover: attributes.as_ref().and_then(playlist_picture),
        owner: reply.text(16),
        length: u32::try_from(total).unwrap_or(u32::MAX),
    }
}

/// A playlist's own picture: the largest sized one, or its picture id.
fn playlist_picture(attributes: &Proto) -> Option<String> {
    attributes
        .messages(13)
        .iter()
        .filter_map(|p| p.text(2))
        .filter_map(|url| uri::image(&url))
        .next_back()
        .or_else(|| attributes.bytes(3).and_then(uri::image_from_id))
}

fn read_search(reply: &Proto) -> SpotifySearch {
    let mut found = SpotifySearch::default();
    for hit in reply.messages(1) {
        let (Some(uri), Some(name)) = (hit.text(1), hit.text(2)) else {
            continue;
        };
        let cover = hit.text(3).and_then(|i| uri::image(&i));
        if let Some(track) = hit.message(5) {
            // Video entries.
            if matches!(track.uint(14), Some(3 | 4)) {
                continue;
            }
            found.songs.push(SpotifySong {
                uri,
                title: name,
                artists: track.messages(4).iter().filter_map(|a| a.text(2)).collect(),
                duration_ms: track.message(18).and_then(|d| d.uint(1)).unwrap_or(0) * 1000,
                cover,
                ..SpotifySong::default()
            });
        } else if let Some(playlist) = hit.message(7) {
            found.playlists.push(SpotifyPlaylist {
                uri,
                name,
                cover,
                owner: playlist.text(5),
                ..SpotifyPlaylist::default()
            });
        }
    }
    found
}

/// Percent-encodes a value for an address.
pub(crate) fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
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

    const GID: [u8; 16] = [0x11; 16];

    fn track_bytes() -> Vec<u8> {
        proto::message(|w| {
            w.bytes(1, &GID);
            w.string(2, "Song Title");
            w.message(3, |w| {
                w.bytes(1, &GID);
                w.string(2, "The Album");
                w.message(17, |w| {
                    w.message(1, |w| {
                        w.bytes(1, &[0xaa; 20]);
                        w.uint(3, 64);
                    });
                    w.message(1, |w| {
                        w.bytes(1, &[0xbb; 20]);
                        w.uint(3, 640);
                    });
                });
            });
            w.message(4, |w| {
                w.string(2, "First Artist");
            });
            w.message(4, |w| {
                w.string(2, "Second Artist");
            });
            // 215,000 ms, zigzag encoded.
            w.uint(7, 430_000);
            w.uint(9, 1);
            w.message(10, |w| {
                w.string(1, "isrc");
                w.string(2, "USRC17607839");
            });
        })
    }

    #[test]
    fn a_track_is_read_from_extended_metadata() {
        let reply = proto::message(|w| {
            w.message(2, |w| {
                w.message(1, |w| {
                    w.uint(1, 200);
                });
                w.message(3, |w| {
                    w.message(1, |w| {
                        w.uint(1, 200);
                    });
                    w.string(2, "spotify:track:abc");
                    w.message(3, |w| {
                        w.string(1, "type.googleapis.com/spotify.metadata.Track");
                        w.bytes(2, &track_bytes());
                    });
                });
                // One Spotify has no details for.
                w.message(3, |w| {
                    w.message(1, |w| {
                        w.uint(1, 404);
                    });
                    w.string(2, "spotify:track:gone");
                });
            });
        });
        let songs = read_tracks(&Proto::parse(&reply).unwrap());
        assert_eq!(songs.len(), 1);
        let song = &songs["spotify:track:abc"];
        assert_eq!(song.title, "Song Title");
        assert_eq!(song.artists, ["First Artist", "Second Artist"]);
        assert_eq!(song.album.as_deref(), Some("The Album"));
        assert!(
            song.album_uri
                .as_deref()
                .unwrap()
                .starts_with("spotify:album:")
        );
        assert_eq!(song.duration_ms, 215_000);
        assert!(song.explicit);
        assert_eq!(song.isrc.as_deref(), Some("USRC17607839"));
        // The largest cover.
        assert_eq!(
            song.cover.as_deref(),
            Some(&*format!("https://i.scdn.co/image/{}", "bb".repeat(20)))
        );
    }

    #[test]
    fn the_rootlist_skips_folders_and_broken_playlists() {
        let reply = proto::message(|w| {
            w.uint(2, 4);
            w.message(5, |w| {
                for uri in [
                    "spotify:start-group:abc:Folder",
                    "spotify:playlist:one",
                    "spotify:playlist:gone",
                    "spotify:end-group:abc",
                ] {
                    w.message(3, |w| {
                        w.string(1, uri);
                    });
                }
                w.message(4, |_| {});
                w.message(4, |w| {
                    w.message(2, |w| {
                        w.string(1, "Road trip");
                        w.string(2, "Songs for the car");
                        w.message(13, |w| {
                            w.string(2, "https://i.scdn.co/image/small");
                        });
                        w.message(13, |w| {
                            w.string(2, "https://i.scdn.co/image/large");
                        });
                    });
                    w.uint(3, 42);
                    w.string(5, "user1");
                });
                w.message(4, |w| {
                    // Status 404, zigzag encoded.
                    w.uint(9, 808);
                });
                w.message(4, |_| {});
            });
        });
        let playlists = read_rootlist(&Proto::parse(&reply).unwrap());
        assert_eq!(playlists.len(), 1);
        let p = &playlists[0];
        assert_eq!(p.uri, "spotify:playlist:one");
        assert_eq!(p.name, "Road trip");
        assert_eq!(p.description.as_deref(), Some("Songs for the car"));
        assert_eq!(p.cover.as_deref(), Some("https://i.scdn.co/image/large"));
        assert_eq!(p.owner.as_deref(), Some("user1"));
        assert_eq!(p.length, 42);
    }

    #[test]
    fn search_keeps_songs_and_playlists_and_drops_videos() {
        let reply = proto::message(|w| {
            w.message(1, |w| {
                w.string(1, "spotify:track:abc");
                w.string(2, "A Song");
                w.string(3, &format!("spotify:image:{}", "cc".repeat(20)));
                w.message(5, |w| {
                    w.message(4, |w| {
                        w.string(2, "Singer");
                    });
                    w.message(18, |w| {
                        w.uint(1, 200);
                    });
                });
            });
            w.message(1, |w| {
                w.string(1, "spotify:track:video");
                w.string(2, "A Video");
                w.message(5, |w| {
                    w.uint(14, 3);
                });
            });
            w.message(1, |w| {
                w.string(1, "spotify:playlist:pl");
                w.string(2, "A Playlist");
                w.message(7, |w| {
                    w.string(5, "Spotify");
                });
            });
        });
        let found = read_search(&Proto::parse(&reply).unwrap());
        assert_eq!(found.songs.len(), 1);
        assert_eq!(found.songs[0].artists, ["Singer"]);
        assert_eq!(found.songs[0].duration_ms, 200_000);
        assert!(found.songs[0].cover.is_some());
        assert_eq!(found.playlists.len(), 1);
        assert_eq!(found.playlists[0].owner.as_deref(), Some("Spotify"));
    }

    #[test]
    fn values_are_percent_encoded() {
        assert_eq!(encode("a b&c/é"), "a%20b%26c%2F%C3%A9");
    }
}
