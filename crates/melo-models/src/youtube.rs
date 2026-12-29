//! YouTube Music types.
//!
//! Pages (home, an album, an artist, a playlist, a mood, the library) all share one shape: an
//! optional header and a list of shelves of items, so the UI can draw any of them the same way.

use serde::{Deserialize, Serialize};

/// A name that may link to a page, such as an artist credited on a song.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct YouTubeLink {
    pub name: String,
    pub browse_id: Option<String>,
}

/// Where a page lives: its id, and the extra parameters some pages need.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct YouTubeBrowse {
    pub browse_id: String,
    pub params: Option<String>,
}

impl YouTubeBrowse {
    pub fn new(browse_id: impl Into<String>) -> Self {
        Self {
            browse_id: browse_id.into(),
            params: None,
        }
    }
}

/// A song (or music video) found on YouTube Music.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct YouTubeSong {
    pub video_id: String,
    pub title: String,
    /// Every credited artist, joined the way YouTube Music shows them.
    pub artist: String,
    /// The credited artists one by one, with their pages where YouTube Music links them.
    #[serde(default)]
    pub artists: Vec<YouTubeLink>,
    pub album: Option<String>,
    #[serde(default)]
    pub album_id: Option<String>,
    /// 0 when YouTube Music doesn't say.
    pub duration_ms: u64,
    /// The largest cover YouTube Music offers.
    pub thumbnail: Option<String>,
    pub explicit: bool,
    /// The song's entry id in a playlist you can edit, needed to remove it.
    #[serde(default)]
    pub set_video_id: Option<String>,
    /// Whether it is in the account's liked songs. `None` when YouTube Music didn't say.
    #[serde(default)]
    pub liked: Option<bool>,
}

/// What a card opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum YouTubeCardKind {
    Album,
    Artist,
    Playlist,
    /// A person's channel, which opens like an artist page.
    Profile,
    /// A mood or genre, opening a page of playlists.
    Category,
}

/// An album, artist, playlist or mood shown as a tile or a row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct YouTubeCard {
    pub kind: YouTubeCardKind,
    pub title: String,
    /// The grey line under the title, such as "Album • 2024" or "12M monthly audience".
    pub subtitle: Option<String>,
    pub thumbnail: Option<String>,
    pub browse: YouTubeBrowse,
    /// The playlist that plays it without opening it, when there is one.
    pub play_playlist_id: Option<String>,
    pub explicit: bool,
    /// The accent colour YouTube Music gives a mood or genre, as 0xAARRGGBB.
    pub color: Option<u32>,
    /// A playlist of the account's own, which it can rename and delete.
    #[serde(default)]
    pub own: bool,
}

/// One of the account's playlists, as the "Add to playlist" box lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct YouTubePlaylistChoice {
    pub playlist_id: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub thumbnail: Option<String>,
    /// The song being added is in it already.
    pub has_song: bool,
}

/// Who can see a playlist.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum YouTubePrivacy {
    #[default]
    Private,
    /// Anyone with the link.
    Unlisted,
    Public,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum YouTubeItem {
    Song(YouTubeSong),
    Card(YouTubeCard),
}

/// How a shelf is laid out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum YouTubeShelfStyle {
    /// Rows, like a track list.
    #[default]
    List,
    /// A row of tiles that scrolls sideways.
    Carousel,
    /// Tiles that wrap.
    Grid,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct YouTubeShelf {
    pub title: Option<String>,
    /// A small line above the title, such as "Classics from every decade".
    pub strapline: Option<String>,
    pub style: YouTubeShelfStyle,
    pub items: Vec<YouTubeItem>,
    /// The page with everything on this shelf, for "More".
    pub more: Option<YouTubeBrowse>,
    /// Fetches the rest of a long list, such as a playlist's tracks.
    pub continuation: Option<String>,
}

/// The top of an album, artist or playlist page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct YouTubeHeader {
    pub title: String,
    /// Such as "Album • 2024" or "Playlist • 2026".
    pub subtitle: Option<String>,
    /// Such as "12 songs • 43 minutes" or "1.2M monthly audience".
    pub second_subtitle: Option<String>,
    pub description: Option<String>,
    pub thumbnail: Option<String>,
    /// The album's artists or the playlist's author.
    pub artists: Vec<YouTubeLink>,
    /// Plays everything in order.
    pub play_playlist_id: Option<String>,
    /// An artist's mix of their songs, or a radio.
    pub radio_playlist_id: Option<String>,
    pub shuffle_playlist_id: Option<String>,
    /// A playlist of the account's own: its songs, name and existence are the listener's to
    /// change.
    #[serde(default)]
    pub own: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum YouTubePageKind {
    Album,
    Artist,
    Playlist,
    Home,
    Category,
    Library,
    #[default]
    Other,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct YouTubePage {
    pub kind: YouTubePageKind,
    pub header: Option<YouTubeHeader>,
    /// Mood and genre shortcuts shown above the home page.
    pub chips: Vec<YouTubeCard>,
    pub shelves: Vec<YouTubeShelf>,
    /// Loads more shelves, as the home page does when you scroll.
    pub continuation: Option<String>,
}

/// What a continuation brought: more shelves for a page, or more items for one shelf.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct YouTubeMore {
    pub shelves: Vec<YouTubeShelf>,
    pub items: Vec<YouTubeItem>,
    pub continuation: Option<String>,
}

/// Which kind of result a search asks for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum YouTubeSearchFilter {
    #[default]
    Songs,
    Videos,
    Albums,
    Artists,
    Playlists,
}

/// A Google account, or a brand account under it, that YouTube Music can use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct YouTubeAccount {
    pub name: String,
    /// The account's handle or email, as YouTube shows it.
    pub handle: Option<String>,
    pub photo: Option<String>,
    /// Which signed-in Google account this is, counting from 0.
    pub auth_user: u32,
    /// Set for a brand account, which acts on behalf of its owner.
    pub page_id: Option<String>,
    pub selected: bool,
}

/// Whether YouTube Music is signed in, and as whom.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct YouTubeSession {
    pub signed_in: bool,
    pub account: Option<YouTubeAccount>,
}
