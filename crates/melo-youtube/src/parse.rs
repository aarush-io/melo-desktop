//! Reads YouTube Music's responses into Melo's types.
//!
//! YouTube Music describes every page as nested "renderers". The same few kinds of item and
//! shelf appear on every page, so they are read here once: a row (`musicResponsiveListItem`),
//! a tile (`musicTwoRowItem`), a mood button, and the shelves that hold them. Fields that are
//! missing are left empty rather than failing the whole page, since YouTube changes them
//! often.

use std::collections::HashSet;

use melo_models::{
    Lyrics, LyricsSource, YouTubeAccount, YouTubeBrowse, YouTubeCard, YouTubeCardKind,
    YouTubeHeader, YouTubeItem, YouTubeLink, YouTubeMore, YouTubePage, YouTubePageKind,
    YouTubeShelf, YouTubeShelfStyle, YouTubeSong,
};
use serde_json::Value;

const SEPARATOR: &str = " • ";

// ---------------------------------------------------------------------------------------------
// Text, images and links

/// The text of a `{runs: [...]}` or `{simpleText: ...}` object.
pub(crate) fn text(v: &Value) -> Option<String> {
    let s = match v["runs"].as_array() {
        Some(runs) => join(runs),
        None => v["simpleText"].as_str()?.to_string(),
    };
    let s = s.trim().to_string();
    (!s.is_empty()).then_some(s)
}

fn runs(v: &Value) -> &[Value] {
    v["runs"].as_array().map(Vec::as_slice).unwrap_or_default()
}

fn join(runs: &[Value]) -> String {
    runs.iter().filter_map(|r| r["text"].as_str()).collect()
}

/// Splits runs at the " • " separators YouTube Music puts between details.
fn parts(runs: &[Value]) -> Vec<&[Value]> {
    runs.split(|r| r["text"].as_str() == Some(SEPARATOR))
        .filter(|p| !p.is_empty())
        .collect()
}

/// The largest image under `v`, wherever its `thumbnails` list sits.
pub(crate) fn thumbnail(v: &Value) -> Option<String> {
    let list = find_key(v, "thumbnails", 6)?.as_array()?;
    let best = list
        .iter()
        .max_by_key(|t| t["width"].as_u64().unwrap_or(0))?;
    best["url"].as_str().map(larger_thumbnail)
}

/// Google's image server takes the size in the address; ask for one fit for a player.
pub(crate) fn larger_thumbnail(url: &str) -> String {
    let square = url.starts_with("https://lh3.googleusercontent.com/")
        || url.starts_with("https://yt3.googleusercontent.com/");
    match url.rfind("=w") {
        Some(i) if square => format!("{}=w544-h544-l90-rj", &url[..i]),
        _ => url.to_string(),
    }
}

/// Finds the first value under `key`, searching no deeper than `depth` levels.
fn find_key<'a>(v: &'a Value, key: &str, depth: usize) -> Option<&'a Value> {
    match v {
        Value::Object(map) => {
            if let Some(found) = map.get(key) {
                return Some(found);
            }
            if depth == 0 {
                return None;
            }
            map.values().find_map(|c| find_key(c, key, depth - 1))
        }
        Value::Array(items) if depth > 0 => items.iter().find_map(|c| find_key(c, key, depth - 1)),
        _ => None,
    }
}

/// Gathers every object under `key`, wherever it sits.
pub(crate) fn collect<'a>(v: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
    match v {
        Value::Object(map) => {
            for (k, child) in map {
                if k == key {
                    out.push(child);
                } else {
                    collect(child, key, out);
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|i| collect(i, key, out)),
        _ => {}
    }
}

/// A page link and the kind of page it opens.
fn browse(endpoint: &Value) -> Option<(YouTubeBrowse, Option<&str>)> {
    let b = &endpoint["browseEndpoint"];
    let id = b["browseId"].as_str()?;
    let page_type = b["browseEndpointContextSupportedConfigs"]["browseEndpointContextMusicConfig"]
        ["pageType"]
        .as_str();
    Some((
        YouTubeBrowse {
            browse_id: id.to_string(),
            params: b["params"].as_str().map(str::to_string),
        },
        page_type,
    ))
}

fn run_page_type(run: &Value) -> Option<&str> {
    browse(&run["navigationEndpoint"]).and_then(|(_, t)| t)
}

fn card_kind(page_type: Option<&str>, browse_id: &str) -> Option<YouTubeCardKind> {
    Some(match page_type {
        Some("MUSIC_PAGE_TYPE_ALBUM" | "MUSIC_PAGE_TYPE_AUDIOBOOK") => YouTubeCardKind::Album,
        Some("MUSIC_PAGE_TYPE_ARTIST" | "MUSIC_PAGE_TYPE_LIBRARY_ARTIST") => {
            YouTubeCardKind::Artist
        }
        Some("MUSIC_PAGE_TYPE_PLAYLIST") => YouTubeCardKind::Playlist,
        Some("MUSIC_PAGE_TYPE_USER_CHANNEL") => YouTubeCardKind::Profile,
        // Podcasts and episodes aren't part of Melo.
        Some(_) => return None,
        None if browse_id.starts_with("MPRE") => YouTubeCardKind::Album,
        None if browse_id.starts_with("VL") => YouTubeCardKind::Playlist,
        None if browse_id.starts_with("UC") => YouTubeCardKind::Artist,
        None if browse_id.starts_with("FEmusic_moods_and_genres") => YouTubeCardKind::Category,
        None => return None,
    })
}

/// The playlist a play button starts, if it has one.
fn play_playlist(v: &Value) -> Option<String> {
    let mut found = Vec::new();
    collect(v, "musicPlayButtonRenderer", &mut found);
    found.iter().find_map(|b| {
        let e = &b["playNavigationEndpoint"];
        e["watchPlaylistEndpoint"]["playlistId"]
            .as_str()
            .or_else(|| e["watchEndpoint"]["playlistId"].as_str())
            .map(str::to_string)
    })
}

fn explicit(v: &Value) -> bool {
    let mut badges = Vec::new();
    collect(v, "musicInlineBadgeRenderer", &mut badges);
    badges
        .iter()
        .any(|b| b["icon"]["iconType"].as_str() == Some("MUSIC_EXPLICIT_BADGE"))
}

/// "3:45" or "1:02:03" in milliseconds.
pub(crate) fn parse_duration(text: &str) -> Option<u64> {
    let parts: Vec<&str> = text.split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    let mut total = 0u64;
    for p in parts {
        if p.is_empty() || p.len() > 2 || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        total = total * 60 + p.parse::<u64>().ok()?;
    }
    Some(total * 1000)
}

/// Words YouTube Music puts first to say what a row is.
fn is_type_label(text: &str) -> bool {
    matches!(
        text,
        "Song" | "Video" | "Album" | "Single" | "EP" | "Playlist" | "Artist" | "Episode" | ""
    )
}

/// Play and view counts, which sit among a song's details.
fn is_count(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.ends_with(" plays")
        || lower.ends_with(" views")
        || lower.ends_with(" play")
        || lower.ends_with(" view")
}

/// The artists credited in a run of details: linked names, or the plain names between joiners
/// such as " & " when YouTube Music links none of them.
fn artist_links(runs: &[Value]) -> Vec<YouTubeLink> {
    let linked: Vec<YouTubeLink> = runs
        .iter()
        .filter_map(|r| {
            let (b, page_type) = browse(&r["navigationEndpoint"])?;
            matches!(
                page_type,
                Some("MUSIC_PAGE_TYPE_ARTIST" | "MUSIC_PAGE_TYPE_USER_CHANNEL")
            )
            .then(|| YouTubeLink {
                name: r["text"].as_str().unwrap_or_default().trim().to_string(),
                browse_id: Some(b.browse_id),
            })
        })
        .collect();
    if !linked.is_empty() {
        return linked;
    }
    runs.iter()
        .filter_map(|r| r["text"].as_str())
        .map(str::trim)
        .filter(|t| !matches!(*t, "" | "&" | ","))
        .map(|t| YouTubeLink {
            name: t.to_string(),
            browse_id: None,
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Items

/// A song from the runs that describe it: who it's by, its album and its length.
#[derive(Default)]
struct SongDetails {
    artist: String,
    artists: Vec<YouTubeLink>,
    album: Option<String>,
    album_id: Option<String>,
    duration_ms: u64,
}

impl SongDetails {
    /// Reads one column of details, like "Artist & Artist • Album • 3:45".
    fn read(&mut self, runs: &[Value]) {
        for part in parts(runs) {
            let text = join(part).trim().to_string();
            if let Some(run) = part
                .iter()
                .find(|r| run_page_type(r) == Some("MUSIC_PAGE_TYPE_ALBUM"))
            {
                self.album = Some(text);
                self.album_id = browse(&run["navigationEndpoint"]).map(|(b, _)| b.browse_id);
            } else if let Some(ms) = parse_duration(&text) {
                self.duration_ms = ms;
            } else if self.artist.is_empty() && !is_type_label(&text) && !is_count(&text) {
                // A four-digit year after the artist is an album's or a video's, not an artist.
                if text.len() == 4 && text.bytes().all(|b| b.is_ascii_digit()) {
                    continue;
                }
                self.artist = text;
                self.artists = artist_links(part);
            }
        }
    }
}

/// A row: a song, or an album, artist or playlist.
pub(crate) fn list_item(item: &Value) -> Option<YouTubeItem> {
    let columns: Vec<&[Value]> = item["flexColumns"]
        .as_array()?
        .iter()
        .map(|c| runs(&c["musicResponsiveListItemFlexColumnRenderer"]["text"]))
        .collect();
    let title_runs = *columns.first()?;
    let title = join(title_runs).trim().to_string();
    if title.is_empty() {
        return None;
    }

    if let Some((b, page_type)) = browse(&item["navigationEndpoint"]) {
        let kind = card_kind(page_type, &b.browse_id)?;
        let subtitle = columns[1..]
            .iter()
            .map(|c| join(c).trim().to_string())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(SEPARATOR);
        return Some(YouTubeItem::Card(YouTubeCard {
            kind,
            title,
            subtitle: (!subtitle.is_empty()).then_some(subtitle),
            thumbnail: thumbnail(&item["thumbnail"]),
            play_playlist_id: play_playlist(&item["overlay"]),
            explicit: explicit(&item["badges"]),
            browse: b,
            color: None,
            own: own_playlist(&item["menu"]),
        }));
    }

    // Songs YouTube Music can't play here are shown greyed out; leave them out.
    if item["musicItemRendererDisplayPolicy"].as_str()
        == Some("MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT")
    {
        return None;
    }
    let video_id = item["playlistItemData"]["videoId"]
        .as_str()
        .or_else(|| title_runs[0]["navigationEndpoint"]["watchEndpoint"]["videoId"].as_str())
        .or_else(|| {
            item["overlay"]["musicItemThumbnailOverlayRenderer"]["content"]
                ["musicPlayButtonRenderer"]["playNavigationEndpoint"]["watchEndpoint"]
                ["videoId"]
                .as_str()
        })?;
    let mut details = SongDetails::default();
    for column in &columns[1..] {
        details.read(column);
    }
    if details.duration_ms == 0 {
        details.duration_ms = item["fixedColumns"][0]["musicResponsiveListItemFixedColumnRenderer"]
            ["text"]
            .pipe(text)
            .as_deref()
            .and_then(parse_duration)
            .unwrap_or(0);
    }
    Some(YouTubeItem::Song(YouTubeSong {
        video_id: video_id.to_string(),
        title,
        artist: details.artist,
        artists: details.artists,
        album: details.album,
        album_id: details.album_id,
        duration_ms: details.duration_ms,
        thumbnail: thumbnail(&item["thumbnail"]),
        explicit: explicit(&item["badges"]),
        set_video_id: item["playlistItemData"]["playlistSetVideoId"]
            .as_str()
            .map(str::to_string),
        liked: liked_in_menu(&item["menu"]),
    }))
}

/// A tile: an album, artist or playlist, or a song or video.
pub(crate) fn two_row_item(item: &Value) -> Option<YouTubeItem> {
    let title = text(&item["title"])?;
    let subtitle_runs = runs(&item["subtitle"]);
    let image = thumbnail(&item["thumbnailRenderer"]);
    let endpoint = &item["navigationEndpoint"];

    if let Some((b, page_type)) = browse(endpoint) {
        let kind = card_kind(page_type, &b.browse_id)?;
        return Some(YouTubeItem::Card(YouTubeCard {
            kind,
            title,
            subtitle: text(&item["subtitle"]),
            thumbnail: image,
            play_playlist_id: play_playlist(&item["thumbnailOverlay"]),
            explicit: explicit(&item["subtitleBadges"]),
            browse: b,
            color: None,
            own: own_playlist(&item["menu"]),
        }));
    }

    let video_id = endpoint["watchEndpoint"]["videoId"].as_str()?;
    let mut details = SongDetails::default();
    details.read(subtitle_runs);
    Some(YouTubeItem::Song(YouTubeSong {
        video_id: video_id.to_string(),
        title,
        artist: details.artist,
        artists: details.artists,
        album: details.album,
        album_id: details.album_id,
        duration_ms: details.duration_ms,
        thumbnail: image,
        explicit: explicit(&item["subtitleBadges"]),
        set_video_id: None,
        liked: liked_in_menu(&item["menu"]),
    }))
}

/// A mood or genre button.
fn nav_button(item: &Value) -> Option<YouTubeItem> {
    let title = text(&item["buttonText"])?;
    let (b, _) = browse(&item["clickCommand"])?;
    Some(YouTubeItem::Card(YouTubeCard {
        kind: YouTubeCardKind::Category,
        title,
        subtitle: None,
        thumbnail: None,
        browse: b,
        play_playlist_id: None,
        explicit: false,
        color: item["solid"]["leftStripeColor"]
            .as_u64()
            .and_then(|c| u32::try_from(c).ok()),
        own: false,
    }))
}

/// Any item YouTube Music puts on a shelf.
fn item(v: &Value) -> Option<YouTubeItem> {
    if let Some(r) = v.get("musicResponsiveListItemRenderer") {
        list_item(r)
    } else if let Some(r) = v.get("musicTwoRowItemRenderer") {
        two_row_item(r)
    } else if let Some(r) = v.get("musicNavigationButtonRenderer") {
        nav_button(r)
    } else {
        None
    }
}

fn items(list: &Value) -> Vec<YouTubeItem> {
    list.as_array()
        .map(|l| l.iter().filter_map(item).collect())
        .unwrap_or_default()
}

/// The other side of a song's Song/Video switch in a `next` reply: for a music video, the
/// plain song (and the other way round), which YouTube may play when it refuses the video.
pub(crate) fn counterpart(root: &Value, video_id: &str) -> Option<String> {
    let mut wrappers = Vec::new();
    collect(root, "playlistPanelVideoWrapperRenderer", &mut wrappers);
    wrappers.into_iter().find_map(|w| {
        let primary = w["primaryRenderer"]["playlistPanelVideoRenderer"]["videoId"].as_str()?;
        if primary != video_id {
            return None;
        }
        w["counterpart"].as_array()?.iter().find_map(|c| {
            c["counterpartRenderer"]["playlistPanelVideoRenderer"]["videoId"]
                .as_str()
                .filter(|id| *id != video_id)
                .map(str::to_string)
        })
    })
}

/// The video a `navigation/resolve_url` reply sends a watch address to.
pub(crate) fn resolved_video(root: &Value) -> Option<String> {
    root["endpoint"]["watchEndpoint"]["videoId"]
        .as_str()
        .map(str::to_string)
}

/// A song in a play queue, as the "up next" and radio lists give it.
pub(crate) fn queue_song(v: &Value) -> Option<YouTubeSong> {
    let video_id = v["videoId"].as_str()?;
    let title = text(&v["title"])?;
    let mut details = SongDetails::default();
    details.read(runs(&v["longBylineText"]));
    if details.duration_ms == 0 {
        details.duration_ms = text(&v["lengthText"])
            .as_deref()
            .and_then(parse_duration)
            .unwrap_or(0);
    }
    Some(YouTubeSong {
        video_id: video_id.to_string(),
        title,
        artist: details.artist,
        artists: details.artists,
        album: details.album,
        album_id: details.album_id,
        duration_ms: details.duration_ms,
        thumbnail: thumbnail(&v["thumbnail"]),
        explicit: explicit(&v["badges"]),
        set_video_id: v["playlistSetVideoId"].as_str().map(str::to_string),
        liked: liked_in_menu(&v["menu"]),
    })
}

/// Whether a playlist's menu offers to edit it, which it does only for the account's own.
fn own_playlist(menu: &Value) -> bool {
    let mut editors = Vec::new();
    collect(menu, "playlistEditorEndpoint", &mut editors);
    !editors.is_empty()
}

/// What YouTube Music calls the state of its thumbs-up button. A dislike is not a like.
fn liked_status(status: &Value) -> Option<bool> {
    match status.as_str()? {
        "LIKE" => Some(true),
        "INDIFFERENT" | "DISLIKE" => Some(false),
        _ => None,
    }
}

/// Whether a song is liked, from its row's menu: either the thumbs-up beside the row, or the
/// menu's own entry, which says what a click would do rather than how things are.
fn liked_in_menu(menu: &Value) -> Option<bool> {
    let menu = &menu["menuRenderer"];
    let list = |key: &str| {
        menu[key]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
    };
    list("topLevelButtons")
        .find_map(|b| liked_status(&b["likeButtonRenderer"]["likeStatus"]))
        .or_else(|| {
            list("items").find_map(|i| {
                let click = &i["toggleMenuServiceItemRenderer"]["defaultServiceEndpoint"];
                click["likeEndpoint"]["status"]
                    .as_str()
                    .map(|s| s != "LIKE")
            })
        })
}

/// Whether `video_id` is liked, from its `next` reply.
pub(crate) fn song_liked(root: &Value, video_id: &str) -> Option<bool> {
    let overlay = &root["playerOverlays"];
    let mut old = Vec::new();
    collect(overlay, "likeButtonRenderer", &mut old);
    let mut entities = Vec::new();
    collect(overlay, "likeStatusEntity", &mut entities);
    old.iter()
        .filter(|b| {
            b["target"]["videoId"]
                .as_str()
                .is_none_or(|id| id == video_id)
        })
        .find_map(|b| liked_status(&b["likeStatus"]))
        .or_else(|| entities.iter().find_map(|e| liked_status(&e["likeStatus"])))
        .or_else(|| {
            let mut rows = Vec::new();
            collect(root, "playlistPanelVideoRenderer", &mut rows);
            rows.into_iter()
                .find(|r| r["videoId"].as_str() == Some(video_id))
                .and_then(|r| liked_in_menu(&r["menu"]))
        })
}

// ---------------------------------------------------------------------------------------------
// Shelves

/// A continuation token, in either of the two shapes YouTube uses.
fn continuation(v: &Value) -> Option<String> {
    let old = v["continuations"][0]
        .as_object()
        .and_then(|c| c.values().find_map(|d| d["continuation"].as_str()));
    old.or_else(|| {
        v["contents"].as_array()?.iter().rev().find_map(|c| {
            c["continuationItemRenderer"]["continuationEndpoint"]["continuationCommand"]["token"]
                .as_str()
        })
    })
    .map(str::to_string)
}

fn more_link(header: &Value) -> Option<YouTubeBrowse> {
    let button = &header["moreContentButton"]["buttonRenderer"]["navigationEndpoint"];
    browse(button)
        .or_else(|| {
            runs(&header["title"])
                .iter()
                .find_map(|r| browse(&r["navigationEndpoint"]))
        })
        .map(|(b, _)| b)
}

/// One shelf, from any of the shelf renderers.
fn shelf(key: &str, v: &Value) -> Option<YouTubeShelf> {
    let shelf = match key {
        "musicShelfRenderer" => YouTubeShelf {
            title: text(&v["title"]),
            strapline: None,
            style: YouTubeShelfStyle::List,
            items: items(&v["contents"]),
            more: browse(&v["bottomEndpoint"])
                .or_else(|| {
                    runs(&v["title"])
                        .iter()
                        .find_map(|r| browse(&r["navigationEndpoint"]))
                })
                .map(|(b, _)| b),
            continuation: continuation(v),
        },
        "musicCarouselShelfRenderer" => {
            let header = &v["header"]["musicCarouselShelfBasicHeaderRenderer"];
            let items = items(&v["contents"]);
            // Song rows in a carousel ("Quick picks") read best as a list.
            let rows = v["contents"][0]
                .get("musicResponsiveListItemRenderer")
                .is_some();
            YouTubeShelf {
                title: text(&header["title"]),
                strapline: text(&header["strapline"]),
                style: if rows {
                    YouTubeShelfStyle::List
                } else {
                    YouTubeShelfStyle::Carousel
                },
                items,
                more: more_link(header),
                continuation: None,
            }
        }
        "musicPlaylistShelfRenderer" => YouTubeShelf {
            title: None,
            strapline: None,
            style: YouTubeShelfStyle::List,
            items: items(&v["contents"]),
            more: None,
            continuation: continuation(v),
        },
        "gridRenderer" => YouTubeShelf {
            title: text(&v["header"]["gridHeaderRenderer"]["title"]),
            strapline: None,
            style: YouTubeShelfStyle::Grid,
            items: items(&v["items"]),
            more: None,
            continuation: continuation(v),
        },
        _ => return None,
    };
    (!shelf.items.is_empty() || shelf.continuation.is_some()).then_some(shelf)
}

/// The shelves in a section list, including those wrapped in item sections.
fn shelves(contents: &Value) -> Vec<YouTubeShelf> {
    let mut out = Vec::new();
    let mut loose = Vec::new();
    for section in contents.as_array().map(Vec::as_slice).unwrap_or_default() {
        let Some((key, v)) = section.as_object().and_then(|o| o.iter().next()) else {
            continue;
        };
        if key == "itemSectionRenderer" {
            for inner in v["contents"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default()
            {
                match inner.as_object().and_then(|o| o.iter().next()) {
                    Some((k, iv)) if k.ends_with("ShelfRenderer") || k == "gridRenderer" => {
                        out.extend(shelf(k, iv));
                    }
                    // Search results without a heading come one row per section.
                    _ => loose.extend(item(inner)),
                }
            }
        } else {
            out.extend(shelf(key, v));
        }
    }
    if !loose.is_empty() {
        out.insert(
            0,
            YouTubeShelf {
                items: loose,
                ..Default::default()
            },
        );
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Pages

fn page_kind(browse_id: &str) -> YouTubePageKind {
    match browse_id {
        id if id.starts_with("MPRE") => YouTubePageKind::Album,
        id if id.starts_with("UC") => YouTubePageKind::Artist,
        id if id.starts_with("VL") => YouTubePageKind::Playlist,
        "FEmusic_home" => YouTubePageKind::Home,
        id if id.starts_with("FEmusic_moods_and_genres") => YouTubePageKind::Category,
        id if id.starts_with("FEmusic_liked") || id.starts_with("FEmusic_library") => {
            YouTubePageKind::Library
        }
        _ => YouTubePageKind::Other,
    }
}

/// The section list holding a page's shelves, and the one holding its header when the page
/// has two columns.
fn section_lists(root: &Value) -> (Option<&Value>, Option<&Value>) {
    let contents = &root["contents"];
    let single = &contents["singleColumnBrowseResultsRenderer"]["tabs"][0]["tabRenderer"]["content"]
        ["sectionListRenderer"];
    if single.is_object() {
        return (Some(single), None);
    }
    let two = &contents["twoColumnBrowseResultsRenderer"];
    let main = &two["secondaryContents"]["sectionListRenderer"];
    let side = &two["tabs"][0]["tabRenderer"]["content"]["sectionListRenderer"];
    (
        main.is_object().then_some(main),
        side.is_object().then_some(side),
    )
}

fn watch_playlist(endpoint: &Value) -> Option<String> {
    endpoint["watchPlaylistEndpoint"]["playlistId"]
        .as_str()
        .or_else(|| endpoint["watchEndpoint"]["playlistId"].as_str())
        .map(str::to_string)
}

/// The header of an album or playlist page.
fn responsive_header(h: &Value) -> YouTubeHeader {
    let mut menu = Vec::new();
    collect(&h["buttons"], "menuNavigationItemRenderer", &mut menu);
    let menu_playlist = |icon: &str| {
        menu.iter().find_map(|m| {
            (m["icon"]["iconType"].as_str() == Some(icon))
                .then(|| watch_playlist(&m["navigationEndpoint"]))
                .flatten()
        })
    };
    let strap = runs(&h["straplineTextOne"]);
    let mut artists = artist_links(strap);
    if artists.is_empty()
        && let Some(name) = text(&h["straplineTextOne"])
    {
        artists.push(YouTubeLink {
            name,
            browse_id: strap
                .iter()
                .find_map(|r| browse(&r["navigationEndpoint"]).map(|(b, _)| b.browse_id)),
        });
    }
    YouTubeHeader {
        title: text(&h["title"]).unwrap_or_default(),
        subtitle: text(&h["subtitle"]),
        second_subtitle: text(&h["secondSubtitle"]),
        description: text(&h["description"]["musicDescriptionShelfRenderer"]["description"]),
        thumbnail: thumbnail(&h["thumbnail"]),
        artists,
        play_playlist_id: play_playlist(&h["buttons"]),
        radio_playlist_id: menu_playlist("MIX"),
        shuffle_playlist_id: menu_playlist("MUSIC_SHUFFLE"),
        own: false,
    }
}

/// The header of an artist page.
fn immersive_header(h: &Value) -> YouTubeHeader {
    let radio = watch_playlist(&h["startRadioButton"]["buttonRenderer"]["navigationEndpoint"]);
    let shuffle = watch_playlist(&h["playButton"]["buttonRenderer"]["navigationEndpoint"]);
    let subscribers = text(
        &h["subscriptionButton"]["subscribeButtonRenderer"]["subscriberCountWithSubscribeText"],
    )
    .or_else(|| text(&h["subscriptionButton"]["subscribeButtonRenderer"]["subscriberCountText"]));
    YouTubeHeader {
        title: text(&h["title"]).unwrap_or_default(),
        subtitle: text(&h["monthlyListenerCount"]),
        second_subtitle: subscribers.map(|s| format!("{s} subscribers")),
        description: text(&h["description"]),
        thumbnail: thumbnail(&h["thumbnail"]),
        artists: Vec::new(),
        play_playlist_id: None,
        radio_playlist_id: radio,
        shuffle_playlist_id: shuffle,
        own: false,
    }
}

fn header(root: &Value, side: Option<&Value>, main: Option<&Value>) -> Option<YouTubeHeader> {
    let top = &root["header"];
    if let Some(h) = top.get("musicImmersiveHeaderRenderer") {
        return Some(immersive_header(h));
    }
    if let Some(h) = top.get("musicVisualHeaderRenderer") {
        return Some(YouTubeHeader {
            title: text(&h["title"]).unwrap_or_default(),
            thumbnail: thumbnail(&h["foregroundThumbnail"]).or_else(|| thumbnail(&h["thumbnail"])),
            ..Default::default()
        });
    }
    let first = |list: Option<&Value>| list.map(|l| &l["contents"][0]).cloned();
    for candidate in [first(side), first(main)].into_iter().flatten() {
        if let Some(h) = candidate.get("musicResponsiveHeaderRenderer") {
            return Some(responsive_header(h));
        }
        if let Some(h) = candidate.get("musicEditablePlaylistDetailHeaderRenderer") {
            let inner = &h["header"]["musicResponsiveHeaderRenderer"];
            if inner.is_object() {
                // Only the account's own playlists come with a header to edit.
                return Some(YouTubeHeader {
                    own: true,
                    ..responsive_header(inner)
                });
            }
        }
    }
    if let Some(h) = top.get("musicHeaderRenderer") {
        return Some(YouTubeHeader {
            title: text(&h["title"]).unwrap_or_default(),
            ..Default::default()
        });
    }
    None
}

fn chips(list: &Value) -> Vec<YouTubeCard> {
    list["header"]["chipCloudRenderer"]["chips"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|c| {
            let c = &c["chipCloudChipRenderer"];
            let title = text(&c["text"])?;
            let (b, _) = browse(&c["navigationEndpoint"])?;
            // Podcasts aren't part of Melo.
            if title == "Podcasts" || b.params.is_none() {
                return None;
            }
            Some(YouTubeCard {
                kind: YouTubeCardKind::Category,
                title,
                subtitle: None,
                thumbnail: None,
                browse: b,
                play_playlist_id: None,
                explicit: false,
                color: None,
                own: false,
            })
        })
        .collect()
}

/// A browse page: an album, artist, playlist, home, mood or library page.
pub(crate) fn page(root: &Value, browse_id: &str) -> YouTubePage {
    let (main, side) = section_lists(root);
    let mut header = header(root, side, main);
    let mut shelves = main
        .map(|l| self::shelves(&l["contents"]))
        .unwrap_or_default();
    let continuation = main.and_then(continuation);
    let chips = main.map(chips).unwrap_or_default();
    let kind = page_kind(browse_id);

    if let Some(h) = header.as_mut() {
        // An artist's "About" shelf holds the description and view count.
        if h.description.is_none() {
            let mut about = Vec::new();
            collect(
                &root["contents"],
                "musicDescriptionShelfRenderer",
                &mut about,
            );
            if let Some(a) = about.first() {
                h.description = text(&a["description"]);
                if h.subtitle.is_none() {
                    h.subtitle = text(&a["subheader"]);
                }
            }
        }
    }

    // Your own playlists have an editing header with no play button, but the page's own id
    // names the playlist: without this they'd only offer Radio.
    if kind == YouTubePageKind::Playlist
        && let Some(h) = header.as_mut()
        && h.play_playlist_id.is_none()
        && let Some(id) = browse_id.strip_prefix("VL").filter(|id| !id.is_empty())
    {
        h.play_playlist_id = Some(id.to_string());
    }

    if kind == YouTubePageKind::Album
        && let Some(h) = &header
    {
        fill_album_details(&mut shelves, h, browse_id);
    }
    // The header on an artist page's song list repeats the page's own title.
    YouTubePage {
        kind,
        header,
        chips,
        shelves,
        continuation,
    }
}

/// Album rows leave out what the header says: the album, its cover and often the artist.
fn fill_album_details(shelves: &mut [YouTubeShelf], header: &YouTubeHeader, browse_id: &str) {
    let Some(tracks) = shelves.first_mut() else {
        return;
    };
    let artist = header
        .artists
        .iter()
        .map(|a| a.name.as_str())
        .collect::<Vec<_>>()
        .join(" & ");
    for item in &mut tracks.items {
        if let YouTubeItem::Song(song) = item {
            song.album.get_or_insert_with(|| header.title.clone());
            song.album_id.get_or_insert_with(|| browse_id.to_string());
            if song.thumbnail.is_none() {
                song.thumbnail.clone_from(&header.thumbnail);
            }
            if song.artist.is_empty() {
                song.artist.clone_from(&artist);
                song.artists.clone_from(&header.artists);
            }
        }
    }
}

/// What a continuation request brought back.
pub(crate) fn more(root: &Value) -> YouTubeMore {
    let cc = &root["continuationContents"];
    if let Some(list) = cc.get("sectionListContinuation") {
        return YouTubeMore {
            shelves: shelves(&list["contents"]),
            items: Vec::new(),
            continuation: continuation(list),
        };
    }
    for key in [
        "musicPlaylistShelfContinuation",
        "musicShelfContinuation",
        "gridContinuation",
    ] {
        if let Some(list) = cc.get(key) {
            let entries = if key == "gridContinuation" {
                &list["items"]
            } else {
                &list["contents"]
            };
            return YouTubeMore {
                shelves: Vec::new(),
                items: items(entries),
                continuation: continuation(list),
            };
        }
    }
    let mut appended = Vec::new();
    collect(
        &root["onResponseReceivedActions"],
        "appendContinuationItemsAction",
        &mut appended,
    );
    let mut out = YouTubeMore::default();
    for a in appended {
        let list = &a["continuationItems"];
        out.items.extend(items(list));
        if out.continuation.is_none() {
            out.continuation = continuation(&serde_json::json!({ "contents": list }));
        }
    }
    out
}

/// Unfiltered search results: the top result, then a shelf for each kind.
pub(crate) fn search_shelves(root: &Value) -> Vec<YouTubeShelf> {
    let contents = &root["contents"]["tabbedSearchResultsRenderer"]["tabs"][0]["tabRenderer"]["content"]
        ["sectionListRenderer"]["contents"];
    let mut out = Vec::new();
    for section in contents.as_array().map(Vec::as_slice).unwrap_or_default() {
        if let Some(top) = section.get("musicCardShelfRenderer") {
            out.extend(top_result(top));
        }
    }
    let rest = shelves(contents);
    let titled = !out.is_empty();
    out.extend(rest.into_iter().map(|mut shelf| {
        if titled && shelf.title.is_none() {
            shelf.title = Some("More results".to_string());
        }
        shelf
    }));
    out
}

/// The big "top result" card and the songs shown with it.
fn top_result(v: &Value) -> Option<YouTubeShelf> {
    let mut items = Vec::new();
    let title = text(&v["title"]);
    let endpoint = runs(&v["title"])
        .iter()
        .map(|r| &r["navigationEndpoint"])
        .find(|e| e.is_object())
        .unwrap_or(&v["onTap"]);
    if let (Some(title), Some((b, page_type))) =
        (title, browse(endpoint).or_else(|| browse(&v["onTap"])))
        && let Some(kind) = card_kind(page_type, &b.browse_id)
    {
        items.push(YouTubeItem::Card(YouTubeCard {
            kind,
            title,
            subtitle: text(&v["subtitle"]),
            thumbnail: thumbnail(&v["thumbnail"]),
            play_playlist_id: play_playlist(&v["thumbnailOverlay"]),
            explicit: explicit(&v["subtitleBadges"]),
            browse: b,
            color: None,
            own: false,
        }));
    }
    // A song or video as the top result.
    if items.is_empty()
        && let Some(video_id) = endpoint["watchEndpoint"]["videoId"]
            .as_str()
            .or_else(|| v["onTap"]["watchEndpoint"]["videoId"].as_str())
        && let Some(title) = text(&v["title"])
    {
        let mut details = SongDetails::default();
        details.read(runs(&v["subtitle"]));
        items.push(YouTubeItem::Song(YouTubeSong {
            video_id: video_id.to_string(),
            title,
            artist: details.artist,
            artists: details.artists,
            album: details.album,
            album_id: details.album_id,
            duration_ms: details.duration_ms,
            thumbnail: thumbnail(&v["thumbnail"]),
            explicit: explicit(&v["subtitleBadges"]),
            set_video_id: None,
            liked: liked_in_menu(&v["menu"]),
        }));
    }
    let mut songs = self::items(&v["contents"]);
    // The songs under an artist leave out the artist's name.
    if let Some(YouTubeItem::Card(card)) = items.first()
        && card.kind == YouTubeCardKind::Artist
    {
        for item in &mut songs {
            if let YouTubeItem::Song(song) = item
                && song.artist.is_empty()
            {
                song.artist.clone_from(&card.title);
                song.artists = vec![YouTubeLink {
                    name: card.title.clone(),
                    browse_id: Some(card.browse.browse_id.clone()),
                }];
            }
        }
    }
    items.extend(songs);
    (!items.is_empty()).then(|| YouTubeShelf {
        title: Some("Top result".to_string()),
        strapline: None,
        style: YouTubeShelfStyle::List,
        items,
        more: None,
        continuation: None,
    })
}

/// Every song or card in search results, in the order YouTube Music shows them.
pub(crate) fn search_results(root: &Value) -> Vec<YouTubeItem> {
    let mut found = Vec::new();
    collect(root, "musicResponsiveListItemRenderer", &mut found);
    let mut seen = HashSet::new();
    found
        .into_iter()
        .filter_map(list_item)
        .filter(|i| seen.insert(item_key(i)))
        .collect()
}

fn item_key(item: &YouTubeItem) -> String {
    match item {
        YouTubeItem::Song(s) => s.video_id.clone(),
        YouTubeItem::Card(c) => c.browse.browse_id.clone(),
    }
}

/// The songs in an "up next" list, such as a radio or an album played from its tile.
pub(crate) fn watch_queue(root: &Value) -> (Vec<YouTubeSong>, Option<String>) {
    let mut panels = Vec::new();
    collect(root, "playlistPanelRenderer", &mut panels);
    collect(root, "playlistPanelContinuation", &mut panels);
    let Some(panel) = panels.first() else {
        return (Vec::new(), None);
    };
    let mut seen = HashSet::new();
    let songs = panel["contents"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|c| {
            c.get("playlistPanelVideoRenderer").or_else(|| {
                c["playlistPanelVideoWrapperRenderer"]["primaryRenderer"]
                    .get("playlistPanelVideoRenderer")
            })
        })
        .filter_map(queue_song)
        .filter(|s| seen.insert(s.video_id.clone()))
        .collect();
    let next = panel["continuations"][0]
        .as_object()
        .and_then(|c| c.values().find_map(|d| d["continuation"].as_str()))
        .map(str::to_string);
    (songs, next)
}

/// The page with a song's lyrics, from the "Lyrics" tab of its "up next" reply. `None`
/// when YouTube Music has no lyrics for it.
pub(crate) fn lyrics_browse_id(root: &Value) -> Option<String> {
    let mut tabs = Vec::new();
    collect(root, "tabRenderer", &mut tabs);
    tabs.iter()
        .filter(|t| !t["unselectable"].as_bool().unwrap_or(false))
        .filter_map(|t| t["endpoint"]["browseEndpoint"].as_object())
        .find(|b| {
            b.get("browseId")
                .and_then(Value::as_str)
                .is_some_and(|id| id.starts_with("MPLY"))
        })
        .and_then(|b| b["browseId"].as_str())
        .map(str::to_string)
}

/// The lyrics page: plain words and the line that credits their source.
pub(crate) fn lyrics(root: &Value) -> Option<Lyrics> {
    let mut shelves = Vec::new();
    collect(root, "musicDescriptionShelfRenderer", &mut shelves);
    let shelf = shelves.first()?;
    let plain = shelf["description"]["runs"]
        .as_array()
        .map(|runs| join(runs))
        .filter(|t| !t.trim().is_empty())?;
    Some(Lyrics {
        source: LyricsSource::YouTubeMusic,
        synced: Vec::new(),
        plain: Some(plain.trim().to_string()),
        instrumental: false,
        credit: text(&shelf["footer"]),
    })
}

/// The suggestions shown while typing a search.
pub(crate) fn suggestions(root: &Value) -> Vec<String> {
    let mut found = Vec::new();
    collect(root, "searchSuggestionRenderer", &mut found);
    found
        .iter()
        .filter_map(|s| text(&s["suggestion"]))
        .collect()
}

/// The accounts a signed-in session can use: the Google account and its brand accounts.
pub(crate) fn accounts(root: &Value, current_user: u32) -> Vec<YouTubeAccount> {
    let mut items = Vec::new();
    collect(root, "accountItem", &mut items);
    items
        .iter()
        .filter_map(|a| {
            let name = text(&a["accountName"])?;
            let mut page_id = None;
            let mut auth_user = None;
            for token in a["serviceEndpoint"]["selectActiveIdentityEndpoint"]["supportedTokens"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default()
            {
                if let Some(id) = token["pageIdToken"]["pageId"].as_str() {
                    page_id = Some(id.to_string());
                }
                if let Some(url) = token["accountSigninToken"]["signinUrl"].as_str() {
                    auth_user = query_number(url, "authuser");
                }
            }
            Some(YouTubeAccount {
                name,
                handle: text(&a["channelHandle"]).or_else(|| text(&a["accountByline"])),
                photo: thumbnail(&a["accountPhoto"]),
                auth_user: auth_user.unwrap_or(current_user),
                page_id,
                selected: a["isSelected"].as_bool().unwrap_or(false),
            })
        })
        .collect()
}

/// A number in an address's query, such as `authuser=1`.
fn query_number(url: &str, key: &str) -> Option<u32> {
    let query = url.split_once('?')?.1;
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        (k == key).then(|| v.parse().ok()).flatten()
    })
}

/// Lets a value be passed to a function in a chain of field lookups.
trait Pipe {
    fn pipe<T>(&self, f: impl FnOnce(&Self) -> T) -> T {
        f(self)
    }
}

impl Pipe for Value {}

#[cfg(test)]
mod tests;
