use super::*;

fn fixture(name: &str) -> Value {
    let path = format!("{}/fixtures/{name}.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn songs(shelf: &YouTubeShelf) -> Vec<&YouTubeSong> {
    shelf
        .items
        .iter()
        .filter_map(|i| match i {
            YouTubeItem::Song(s) => Some(s),
            YouTubeItem::Card(_) => None,
        })
        .collect()
}

fn cards(items: &[YouTubeItem]) -> Vec<&YouTubeCard> {
    items
        .iter()
        .filter_map(|i| match i {
            YouTubeItem::Card(c) => Some(c),
            YouTubeItem::Song(_) => None,
        })
        .collect()
}

#[test]
fn album_page() {
    let page = page(&fixture("album"), "MPREb_Zvv2kSkk4nR");
    assert_eq!(page.kind, YouTubePageKind::Album);
    let header = page.header.as_ref().unwrap();
    assert_eq!(header.title, "Don't Try This At Home");
    assert_eq!(header.subtitle.as_deref(), Some("EP • 2026"));
    assert_eq!(
        header.second_subtitle.as_deref(),
        Some("6 songs • 21 minutes")
    );
    let names: Vec<&str> = header.artists.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["KR$NA", "Seedhe Maut"]);
    assert_eq!(
        header.artists[1].browse_id.as_deref(),
        Some("UCL0-89BZ7NWvJfmwDunDJ-A")
    );
    assert!(
        header
            .play_playlist_id
            .as_deref()
            .unwrap()
            .starts_with("OLAK5uy_")
    );
    assert!(
        header
            .radio_playlist_id
            .as_deref()
            .unwrap()
            .starts_with("RDAMPL")
    );
    assert!(
        header
            .thumbnail
            .as_deref()
            .unwrap()
            .ends_with("=w544-h544-l90-rj")
    );

    let tracks = songs(&page.shelves[0]);
    assert_eq!(tracks[0].title, "BUZZ");
    assert_eq!(tracks[0].video_id, "EtRDi6HhCfg");
    assert_eq!(tracks[0].duration_ms, 226_000);
    assert!(tracks[0].explicit);
    assert!(!tracks[2].explicit);
    // Album rows leave these out; the page fills them in from the header.
    assert_eq!(tracks[0].album.as_deref(), Some("Don't Try This At Home"));
    assert_eq!(tracks[0].album_id.as_deref(), Some("MPREb_Zvv2kSkk4nR"));
    assert_eq!(tracks[0].thumbnail, header.thumbnail);
    assert_eq!(tracks[0].artist, "Seedhe Maut & KR$NA");

    let more = &page.shelves[1];
    assert_eq!(more.title.as_deref(), Some("Releases for you"));
    assert_eq!(more.style, YouTubeShelfStyle::Carousel);
    assert_eq!(cards(&more.items)[0].kind, YouTubeCardKind::Album);
}

#[test]
fn artist_page() {
    let page = page(&fixture("artist"), "UCL0-89BZ7NWvJfmwDunDJ-A");
    assert_eq!(page.kind, YouTubePageKind::Artist);
    let header = page.header.as_ref().unwrap();
    assert_eq!(header.title, "Seedhe Maut");
    assert_eq!(header.subtitle.as_deref(), Some("13.9M monthly audience"));
    assert!(
        header
            .description
            .as_deref()
            .unwrap()
            .starts_with("Best in the business")
    );
    assert!(header.radio_playlist_id.is_some());
    assert!(header.shuffle_playlist_id.is_some());

    let titles: Vec<&str> = page
        .shelves
        .iter()
        .filter_map(|s| s.title.as_deref())
        .collect();
    assert_eq!(
        &titles[..4],
        ["Top songs", "Albums", "Singles & EPs", "Videos"]
    );
    let top = &page.shelves[0];
    assert_eq!(top.style, YouTubeShelfStyle::List);
    assert!(top.more.as_ref().unwrap().browse_id.starts_with("VL"));
    assert_eq!(songs(top)[0].artists.len(), 3);
    let singles = &page.shelves[2];
    assert!(singles.more.as_ref().unwrap().params.is_some());
    assert_eq!(
        cards(&singles.items)[0].subtitle.as_deref(),
        Some("EP • 2026")
    );
}

#[test]
fn playlist_page() {
    let page = page(&fixture("playlist"), "VLPLplTdGhSRIThDvmRW0zVuI7opZLKj1ZLm");
    assert_eq!(page.kind, YouTubePageKind::Playlist);
    let header = page.header.as_ref().unwrap();
    assert_eq!(header.title, "Seedhe Maut Bangers");
    assert_eq!(
        header.play_playlist_id.as_deref(),
        Some("PLplTdGhSRIThDvmRW0zVuI7opZLKj1ZLm")
    );
    let tracks = songs(&page.shelves[0]);
    assert_eq!(tracks[1].title, "Fanne Khan");
    assert_eq!(tracks[1].artist, "Seedhe Maut & yungsta");
    assert_eq!(tracks[1].album.as_deref(), Some("Lunch Break"));
    assert!(tracks[1].album_id.as_deref().unwrap().starts_with("MPREb_"));
    assert_eq!(tracks[1].duration_ms, 243_000);
    assert!(tracks[1].set_video_id.is_some());
    // Related playlists come in a second request.
    assert!(page.continuation.is_some());
    let more = more(&fixture("playlist_continuation"));
    assert_eq!(more.shelves[0].title.as_deref(), Some("Related playlists"));
}

#[test]
fn long_lists_end_with_a_token_for_the_rest() {
    let page = page(&fixture("artist_songs"), "VLOLAK5uy_x");
    let shelf = &page.shelves[0];
    assert!(!shelf.items.is_empty());
    assert!(shelf.continuation.is_some());
}

#[test]
fn home_page() {
    let page = page(&fixture("home"), "FEmusic_home");
    assert_eq!(page.kind, YouTubePageKind::Home);
    let chips: Vec<&str> = page.chips.iter().map(|c| c.title.as_str()).collect();
    assert_eq!(&chips[..2], ["Energize", "Feel good"]);
    assert!(page.chips.iter().all(|c| c.browse.params.is_some()));
    let first = &page.shelves[0];
    assert_eq!(first.title.as_deref(), Some("The holiday season"));
    let card = cards(&first.items)[0];
    assert_eq!(card.kind, YouTubeCardKind::Playlist);
    assert!(card.play_playlist_id.is_some());
    assert!(page.continuation.is_some());

    let more = more(&fixture("home_continuation"));
    assert_eq!(
        more.shelves[0].title.as_deref(),
        Some("Irresistible sing-alongs")
    );
    assert!(more.continuation.is_some());
}

#[test]
fn moods_and_genres() {
    let page = page(&fixture("moods"), "FEmusic_moods_and_genres");
    let titles: Vec<&str> = page
        .shelves
        .iter()
        .filter_map(|s| s.title.as_deref())
        .collect();
    assert_eq!(titles, ["Moods & moments", "Genres"]);
    assert_eq!(page.shelves[0].style, YouTubeShelfStyle::Grid);
    let chill = cards(&page.shelves[0].items)[0];
    assert_eq!(chill.title, "Chill");
    assert_eq!(chill.kind, YouTubeCardKind::Category);
    assert!(chill.color.is_some());
    assert!(chill.browse.params.is_some());

    let category = self::page(
        &fixture("mood_category"),
        "FEmusic_moods_and_genres_category",
    );
    assert_eq!(category.header.unwrap().title, "Chill");
    let first = &category.shelves[0];
    assert_eq!(cards(&first.items)[0].kind, YouTubeCardKind::Playlist);
}

#[test]
fn search_results_by_kind() {
    let albums = search_results(&fixture("search_albums"));
    let first = cards(&albums)[0];
    assert_eq!(first.kind, YouTubeCardKind::Album);
    assert_eq!(first.title, "Don't Try This At Home");
    assert_eq!(
        first.subtitle.as_deref(),
        Some("EP • KR$NA & Seedhe Maut • 2026")
    );
    assert!(first.browse.browse_id.starts_with("MPREb_"));

    let artists = search_results(&fixture("search_artists"));
    let first = cards(&artists)[0];
    assert_eq!(first.kind, YouTubeCardKind::Artist);
    assert_eq!(first.title, "Seedhe Maut");
    assert!(first.browse.browse_id.starts_with("UC"));

    let playlists = search_results(&fixture("search_playlists"));
    let first = cards(&playlists)[0];
    assert_eq!(first.kind, YouTubeCardKind::Playlist);
    assert!(first.browse.browse_id.starts_with("VL"));

    let all = search_results(&fixture("search_all"));
    assert!(all.iter().any(|i| matches!(i, YouTubeItem::Song(_))));
    assert!(
        cards(&all)
            .iter()
            .any(|c| c.kind == YouTubeCardKind::Artist)
    );
}

#[test]
fn search_everything() {
    let shelves = search_shelves(&fixture("search_all"));
    let top = &shelves[0];
    assert_eq!(top.title.as_deref(), Some("Top result"));
    let YouTubeItem::Card(card) = &top.items[0] else {
        panic!("the top result should be the artist");
    };
    assert_eq!(card.kind, YouTubeCardKind::Artist);
    assert_eq!(card.title, "Seedhe Maut");
    let YouTubeItem::Song(song) = &top.items[1] else {
        panic!("songs should follow the top result");
    };
    assert_eq!(song.artist, "Seedhe Maut");
    assert_eq!(
        song.artists[0].browse_id.as_deref(),
        Some("UCL0-89BZ7NWvJfmwDunDJ-A")
    );
    assert!(shelves.len() > 1);
}

#[test]
fn a_song_as_the_top_result() {
    let root = serde_json::json!({"contents": {"tabbedSearchResultsRenderer": {"tabs": [{"tabRenderer": {"content": {"sectionListRenderer": {"contents": [
        {"musicCardShelfRenderer": {
            "title": {"runs": [{"text": "101", "navigationEndpoint": {"watchEndpoint": {"videoId": "IUFPs3j341k"}}}]},
            "subtitle": {"runs": [
                {"text": "Video"}, {"text": " • "},
                {"text": "Seedhe Maut", "navigationEndpoint": {"browseEndpoint": {"browseId": "UCL0-89BZ7NWvJfmwDunDJ-A", "browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": "MUSIC_PAGE_TYPE_ARTIST"}}}}},
                {"text": " • "}, {"text": "12M views"}, {"text": " • "}, {"text": "3:18"}
            ]},
            "onTap": {"watchEndpoint": {"videoId": "IUFPs3j341k"}}
        }}
    ]}}}}]}}});
    let shelves = search_shelves(&root);
    let YouTubeItem::Song(song) = &shelves[0].items[0] else {
        panic!("the top result should be the song");
    };
    assert_eq!(song.video_id, "IUFPs3j341k");
    assert_eq!(song.title, "101");
    assert_eq!(song.artist, "Seedhe Maut");
    assert_eq!(song.duration_ms, 198_000);
}

#[test]
fn radio_queue() {
    let (songs, next) = watch_queue(&fixture("next"));
    assert_eq!(songs[0].title, "101");
    assert_eq!(songs[0].artist, "Seedhe Maut");
    assert_eq!(songs[0].album.as_deref(), Some("101"));
    assert_eq!(songs[0].duration_ms, 198_000);
    assert_eq!(songs[1].artist, "Seedhe Maut & MC STAN");
    let _ = next;
}

#[test]
fn search_suggestions() {
    let s = suggestions(&fixture("search_suggestions"));
    assert_eq!(s[0], "seedhe maut");
}

#[test]
fn appended_items_are_read() {
    let root = serde_json::json!({ "onResponseReceivedActions": [{ "appendContinuationItemsAction": {
        "continuationItems": [
            { "musicResponsiveListItemRenderer": {
                "flexColumns": [
                    { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Song A" }] } } },
                    { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Artist" }] } } }
                ],
                "playlistItemData": { "videoId": "aaaaaaaaaaa" }
            }},
            { "continuationItemRenderer": { "continuationEndpoint": { "continuationCommand": { "token": "next-page" } } } }
        ]
    }}]});
    let more = more(&root);
    assert_eq!(more.items.len(), 1);
    assert_eq!(more.continuation.as_deref(), Some("next-page"));
}

#[test]
fn accounts_with_a_brand_account() {
    let root = serde_json::json!({ "actions": [{ "getMultiPageMenuAction": { "menu": { "multiPageMenuRenderer": {
        "sections": [{ "accountSectionListRenderer": { "contents": [{ "accountItemSectionRenderer": { "contents": [
            { "accountItem": {
                "accountName": { "simpleText": "Aarush" },
                "accountPhoto": { "thumbnails": [{ "url": "https://yt3.ggpht.com/a=s88", "width": 88 }] },
                "isSelected": true,
                "channelHandle": { "simpleText": "@aarush" },
                "serviceEndpoint": { "selectActiveIdentityEndpoint": { "supportedTokens": [
                    { "accountSigninToken": { "signinUrl": "https://music.youtube.com/signin?authuser=0" } }
                ]}}
            }},
            { "accountItem": {
                "accountName": { "simpleText": "Melo Mixes" },
                "isSelected": false,
                "serviceEndpoint": { "selectActiveIdentityEndpoint": { "supportedTokens": [
                    { "pageIdToken": { "pageId": "111222333" } },
                    { "accountSigninToken": { "signinUrl": "https://music.youtube.com/signin?authuser=1&x=y" } }
                ]}}
            }}
        ]}}]}}]
    }}}}]});
    let accounts = accounts(&root, 0);
    assert_eq!(accounts.len(), 2);
    assert_eq!(accounts[0].name, "Aarush");
    assert_eq!(accounts[0].handle.as_deref(), Some("@aarush"));
    assert!(accounts[0].selected);
    assert_eq!(accounts[0].page_id, None);
    assert_eq!(accounts[1].page_id.as_deref(), Some("111222333"));
    assert_eq!(accounts[1].auth_user, 1);
}

#[test]
fn rows_with_artists_album_and_length() {
    let run = |t: &str| serde_json::json!({ "text": t });
    let link = |t: &str, page: &str, id: &str| {
        serde_json::json!({ "text": t, "navigationEndpoint": { "browseEndpoint": {
            "browseId": id,
            "browseEndpointContextSupportedConfigs": { "browseEndpointContextMusicConfig": { "pageType": page } }
        }}})
    };
    let row = serde_json::json!({
        "flexColumns": [
            { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [
                { "text": "101", "navigationEndpoint": { "watchEndpoint": { "videoId": "abc12345678" } } }
            ]}}},
            { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [
                link("Seedhe Maut", "MUSIC_PAGE_TYPE_ARTIST", "UC1"), run(" & "),
                link("Sez on the Beat", "MUSIC_PAGE_TYPE_ARTIST", "UC2"), run(" • "),
                link("Nayaab", "MUSIC_PAGE_TYPE_ALBUM", "MPREb_1"), run(" • "), run("3:41")
            ]}}}
        ]
    });
    let Some(YouTubeItem::Song(song)) = list_item(&row) else {
        panic!("not a song");
    };
    assert_eq!(song.artist, "Seedhe Maut & Sez on the Beat");
    assert_eq!(song.artists.len(), 2);
    assert_eq!(song.album.as_deref(), Some("Nayaab"));
    assert_eq!(song.album_id.as_deref(), Some("MPREb_1"));
    assert_eq!(song.duration_ms, 221_000);
}

#[test]
fn durations() {
    assert_eq!(parse_duration("0:59"), Some(59_000));
    assert_eq!(parse_duration("1:02:03"), Some(3_723_000));
    assert_eq!(parse_duration("1.2M plays"), None);
    assert_eq!(parse_duration("2025"), None);
}

#[test]
fn thumbnails_are_only_resized_on_googles_image_server() {
    assert_eq!(
        larger_thumbnail("https://lh3.googleusercontent.com/abc=w60-h60-l90-rj"),
        "https://lh3.googleusercontent.com/abc=w544-h544-l90-rj"
    );
    assert_eq!(
        larger_thumbnail("https://i.ytimg.com/vi/x/hqdefault.jpg?w=1"),
        "https://i.ytimg.com/vi/x/hqdefault.jpg?w=1"
    );
}

#[test]
fn finds_the_lyrics_page_of_a_song() {
    let root = fixture("next");
    assert_eq!(
        lyrics_browse_id(&root).as_deref(),
        Some("MPLYt_msxiKPGhrJy-1")
    );
    let none = serde_json::json!({"tabs": [{"tabRenderer": {"title": "Lyrics", "unselectable": true,
        "endpoint": {"browseEndpoint": {"browseId": "MPLYt_x"}}}}]});
    assert_eq!(lyrics_browse_id(&none), None);
}

#[test]
fn reads_a_lyrics_page() {
    let root = serde_json::json!({"contents": {"sectionListRenderer": {"contents": [
        {"musicDescriptionShelfRenderer": {
            "description": {"runs": [{"text": "Line one\r\nLine two"}]},
            "footer": {"runs": [{"text": "Source: Musixmatch"}]}
        }}
    ]}}});
    let lyrics = lyrics(&root).unwrap();
    assert_eq!(lyrics.plain.as_deref(), Some("Line one\r\nLine two"));
    assert_eq!(lyrics.credit.as_deref(), Some("Source: Musixmatch"));
    assert!(!lyrics.is_synced());
}

#[test]
fn your_own_playlists_can_be_played() {
    // The editing header of a playlist you made has no play button.
    let root = serde_json::json!({
        "contents": {"twoColumnBrowseResultsRenderer": {
            "tabs": [{"tabRenderer": {"content": {"sectionListRenderer": {"contents": [
                {"musicEditablePlaylistDetailHeaderRenderer": {"header": {
                    "musicResponsiveHeaderRenderer": {"title": {"runs": [{"text": "Mine"}]}}
                }}}
            ]}}}}],
            "secondaryContents": {"sectionListRenderer": {"contents": []}}
        }}
    });
    let page = page(&root, "VLPLmine123");
    let header = page.header.unwrap();
    assert_eq!(header.title, "Mine");
    assert_eq!(header.play_playlist_id.as_deref(), Some("PLmine123"));
}

#[test]
fn finds_the_song_version_of_a_music_video() {
    let root = serde_json::json!({"contents": {"playlistPanelRenderer": {"contents": [
        {"playlistPanelVideoRenderer": {"videoId": "otherSong01"}},
        {"playlistPanelVideoWrapperRenderer": {
            "primaryRenderer": {"playlistPanelVideoRenderer": {"videoId": "musicVideo1"}},
            "counterpart": [{"counterpartRenderer": {"playlistPanelVideoRenderer": {"videoId": "songVersion"}}}]
        }}
    ]}}});
    assert_eq!(
        counterpart(&root, "musicVideo1").as_deref(),
        Some("songVersion")
    );
    assert_eq!(counterpart(&root, "otherSong01"), None);
    let resolved = serde_json::json!({"endpoint": {"watchEndpoint": {"videoId": "songVersion"}}});
    assert_eq!(resolved_video(&resolved).as_deref(), Some("songVersion"));
}

#[test]
fn a_row_says_whether_its_song_is_liked() {
    let row = |menu: serde_json::Value| {
        let item = serde_json::json!({
            "flexColumns": [
                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Song" }] } } }
            ],
            "playlistItemData": { "videoId": "aaaaaaaaaaa" },
            "menu": { "menuRenderer": menu }
        });
        match list_item(&item) {
            Some(YouTubeItem::Song(s)) => s.liked,
            _ => panic!("a song"),
        }
    };
    let button = |status: &str| {
        row(
            serde_json::json!({ "topLevelButtons": [{ "likeButtonRenderer": { "likeStatus": status } }] }),
        )
    };
    assert_eq!(button("LIKE"), Some(true));
    assert_eq!(button("INDIFFERENT"), Some(false));
    assert_eq!(button("DISLIKE"), Some(false));
    // The menu's entry says what a click does: one that likes means it isn't liked yet.
    let entry = |status: &str| {
        row(serde_json::json!({ "items": [
            { "menuNavigationItemRenderer": {} },
            { "toggleMenuServiceItemRenderer": { "defaultServiceEndpoint": { "likeEndpoint": { "status": status } } } }
        ] }))
    };
    assert_eq!(entry("LIKE"), Some(false));
    assert_eq!(entry("INDIFFERENT"), Some(true));
    assert_eq!(row(serde_json::json!({})), None);
}

#[test]
fn the_song_playing_says_whether_it_is_liked() {
    let mut root = fixture("next");
    assert_eq!(song_liked(&root, "bopjlnOHj4"), Some(false));
    let entity = root
        .pointer_mut("/playerOverlays/playerOverlayRenderer/videoActionBar/videoActionBarViewModel/buttons/0/buttonViewModel/segmentedLikeDislikeButtonViewModel/likeButtonViewModel/likeButtonViewModel/likeStatusEntity/likeStatus")
        .unwrap();
    *entity = "LIKE".into();
    assert_eq!(song_liked(&root, "bopjlnOHj4"), Some(true));
    let old = serde_json::json!({ "playerOverlays": { "playerOverlayRenderer": { "actions": [
        { "likeButtonRenderer": { "target": { "videoId": "aaaaaaaaaaa" }, "likeStatus": "LIKE" } }
    ] } } });
    assert_eq!(song_liked(&old, "aaaaaaaaaaa"), Some(true));
    assert_eq!(song_liked(&old, "bbbbbbbbbbb"), None);
}

#[test]
fn only_a_playlist_with_a_header_to_edit_is_the_accounts_own() {
    let header = serde_json::json!({ "musicResponsiveHeaderRenderer": { "title": { "runs": [{ "text": "Mine" }] } } });
    let at = |first: serde_json::Value| {
        let root = serde_json::json!({ "contents": { "twoColumnBrowseResultsRenderer": { "tabs": [
            { "tabRenderer": { "content": { "sectionListRenderer": { "contents": [first] } } } }
        ] } } });
        page(&root, "VLPLx").header.unwrap()
    };
    assert!(!at(header.clone()).own);
    let mine = at(
        serde_json::json!({ "musicEditablePlaylistDetailHeaderRenderer": { "header": header } }),
    );
    assert!(mine.own);
    assert_eq!(mine.title, "Mine");

    let tile = |menu: serde_json::Value| {
        let item = serde_json::json!({
            "title": { "runs": [{ "text": "Mine" }] },
            "navigationEndpoint": { "browseEndpoint": { "browseId": "VLPLx" } },
            "menu": { "menuRenderer": { "items": menu } }
        });
        match two_row_item(&item) {
            Some(YouTubeItem::Card(c)) => c.own,
            _ => panic!("a card"),
        }
    };
    assert!(tile(
        serde_json::json!([{ "menuNavigationItemRenderer": { "navigationEndpoint": { "playlistEditorEndpoint": { "playlistId": "PLx" } } } }])
    ));
    assert!(!tile(serde_json::json!([])));
}

#[test]
fn a_song_that_is_in_a_playlist_twice_comes_twice() {
    let row = |set: &str| {
        serde_json::json!({ "playlistPanelVideoRenderer": {
            "videoId": "aaaaaaaaaaa", "title": { "runs": [{ "text": "Twice" }] }, "playlistSetVideoId": set
        } })
    };
    let root =
        serde_json::json!({ "playlistPanelRenderer": { "contents": [row("S1"), row("S2")] } });
    let (songs, _) = watch_queue(&root);
    let sets: Vec<_> = songs.iter().map(|s| s.set_video_id.as_deref()).collect();
    assert_eq!(sets, [Some("S1"), Some("S2")]);
    let (once, ()) = crate::once_each((songs, ()));
    assert_eq!(once.len(), 1);
}
