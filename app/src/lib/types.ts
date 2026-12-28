// Mirrors of the Rust types the shell sends over IPC.
// Keep in step with crates/melo-models and app/src-tauri/src/commands.rs.

export type Theme = "system" | "light" | "dark" | "black";
export type StreamQuality = "low" | "normal" | "high";
export type UpdateChannel = "stable" | "beta";
export type AccentSource = "style" | "cover" | "system" | "custom";
export type Backdrop = "glow" | "aurora" | "mesh" | "grain" | "plain";
export type LyricsAlign = "left" | "center";
/** Lyrics in Latin letters: not, under each line, or instead of it. */
export type LyricsLatin = "off" | "under" | "instead";

/** How lyrics look in one place: the side panel or the song view. */
export interface LyricsLook {
  /** Percent of the usual size, 70 to 160. */
  size: number;
  align: LyricsAlign;
  latin: LyricsLatin;
}

/** The colours lyrics are drawn in, each `#rrggbb`, or "" to follow the cover and style. */
export interface LyricsColours {
  sung: string;
  upcoming: string;
  past: string;
  background: string;
}

export interface Settings {
  theme: Theme;
  /** Read only when `accent_source` is missing (settings saved before it). */
  colour_from_cover: boolean;
  accent_source: AccentSource | null;
  /** `#rrggbb`, used when the source is "custom". */
  accent_custom: string;
  /** Newest first, at most eight. */
  recent_colours: string[];
  /** The id of the app font pair, or "" for Melo's own. */
  font: string;
  backdrop: Backdrop;
  lyrics_panel: LyricsLook;
  lyrics_stage: LyricsLook;
  lyrics_colours: LyricsColours;
  lyrics_netease: boolean;
  normalize_volume: boolean;
  stream_quality: StreamQuality;
  close_to_tray: boolean;
  /** Open with the queue from last time, paused where it was. */
  remember_queue: boolean;
  /** Play songs like the last one when the queue ends. */
  similar_songs: boolean;
  discord_presence: boolean;
  language: string | null;
  /** 0 to 100. */
  volume: number;
  shuffle: boolean;
  repeat: Repeat;
  /** Count this app in Melo's live listener count. */
  live_count: boolean;
  /** Look for a new version at start and every few hours. */
  check_updates: boolean;
  /** Beta counts only once this computer has joined the private beta with a code. */
  update_channel: UpdateChannel;
  /** Seconds one song fades into the next; 0 for none. */
  crossfade_secs: number;
  eq_enabled: boolean;
  /** The preset the bands came from, or "custom". */
  eq_preset: string;
  /** Tenths of a dB. */
  eq_preamp: number;
  /** Ten bands, 32 Hz to 16 kHz, in tenths of a dB. */
  eq_bands: number[];
  /** Play each song exclusively at its own rate, untouched. Windows only for now. */
  bit_perfect: boolean;
  /** The Melo Together server new rooms go on; empty for Melo's own. */
  together_server: string;
  /** The name others see in a Together room; empty for this computer's name. */
  together_name: string;
  /** Tell the scrobbling services what is playing as it starts. */
  scrobble_now_playing: boolean;
  /** Send only the first credited artist. */
  scrobble_primary_artist_only: boolean;
  /** Play only what is downloaded and send nothing over the network. */
  offline_mode: boolean;
  /** How bars, panels and cards are drawn. Glass and frost show the cover through them. */
  style: Style;
  /** Liquid Glass only: thick and milky instead of thin and clear. */
  glass_frosted: boolean;
  /** Dot only: album art in black and white. */
  dot_monochrome: boolean;
  /** Id of the theme pack in use, or "" for none. */
  pack: string;
  /** What the full-screen song view shows. */
  scene: Scene;
  /** Interface size in percent per display name; "" is the size for any other display. */
  ui_scales: Record<string, number>;
  /** How much the interface moves. */
  motion: Motion;
  /** Play YouTube Music and Spotify songs from an add-on that holds the same recording. */
  direct_source_stream: boolean;
  /** How far an add-on copy's length may differ from the song's, in seconds (1 to 15). */
  addon_tolerance_secs: number;
  /** Whether the hotkeys work while another app is in front. */
  global_hotkeys: boolean;
  hotkeys: Hotkeys;
}

export type HotkeyAction =
  | "play_pause"
  | "next"
  | "previous"
  | "volume_up"
  | "volume_down"
  | "mini_player"
  | "desktop_lyrics";

/** Each action's keys, such as `CmdOrCtrl+Alt+KeyP`, or "" for none. */
export type Hotkeys = Record<HotkeyAction, string>;

export const defaultHotkeys: Hotkeys = {
  play_pause: "CmdOrCtrl+Alt+KeyP",
  next: "CmdOrCtrl+Alt+Period",
  previous: "CmdOrCtrl+Alt+Comma",
  volume_up: "CmdOrCtrl+Alt+Equal",
  volume_down: "CmdOrCtrl+Alt+Minus",
  mini_player: "CmdOrCtrl+Alt+KeyM",
  desktop_lyrics: "CmdOrCtrl+Alt+KeyL",
};

/** The personality of the interface; the theme is only its brightness. */
export type Motion = "full" | "calm" | "off";
export type Scene = "classic" | "vinyl" | "cassette" | "dot";
export type Style = "melo" | "liquid_glass" | "dot";

export interface AppInfo {
  version: string;
  data_dir: string;
  log_dir: string;
  schema_version: number;
  /** Whether this system can play bit-perfect. */
  bit_perfect: boolean;
}

export const defaultSettings: Settings = {
  theme: "system",
  colour_from_cover: true,
  accent_source: null,
  accent_custom: "",
  recent_colours: [],
  font: "",
  backdrop: "glow",
  lyrics_panel: { size: 100, align: "left", latin: "off" },
  lyrics_stage: { size: 100, align: "left", latin: "off" },
  lyrics_colours: { sung: "", upcoming: "", past: "", background: "" },
  lyrics_netease: true,
  normalize_volume: true,
  stream_quality: "high",
  close_to_tray: false,
  remember_queue: true,
  similar_songs: true,
  discord_presence: false,
  language: null,
  volume: 100,
  shuffle: false,
  repeat: "off",
  live_count: true,
  check_updates: true,
  update_channel: "stable",
  crossfade_secs: 0,
  eq_enabled: false,
  eq_preset: "flat",
  eq_preamp: 0,
  eq_bands: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
  bit_perfect: false,
  together_server: "",
  together_name: "",
  scrobble_now_playing: true,
  scrobble_primary_artist_only: false,
  offline_mode: false,
  style: "melo",
  glass_frosted: false,
  dot_monochrome: false,
  pack: "",
  scene: "classic",
  ui_scales: {},
  motion: "full",
  direct_source_stream: false,
  addon_tolerance_secs: 5,
  global_hotkeys: true,
  hotkeys: { ...defaultHotkeys },
};

export type Repeat = "off" | "all" | "one";
export type PlaybackStatus = "stopped" | "playing" | "paused";

export interface Folder {
  id: number;
  path: string;
  track_count: number;
}

export interface Track {
  id: number;
  path: string;
  title: string;
  artist: string;
  album: string | null;
  album_id: number | null;
  album_artist: string | null;
  track_no: number | null;
  disc_no: number | null;
  year: number | null;
  duration_ms: number;
  /** File name in the cover cache. */
  art: string | null;
  gain_db: number | null;
  /** Set for a YouTube song. Its file is fetched just before it plays. */
  video_id?: string | null;
  /** The cover on the web, shown until the song has been fetched. */
  art_url?: string | null;
  /** Set for a Spotify song. It plays through its match on YouTube Music. */
  spotify_uri?: string | null;
  /** Set for a song from one of the listener's add-ons. */
  addon?: { addon_id: string; track_id: string } | null;
  /** What the audio is, when it came from an add-on: "Lossless 24-bit 96.0 kHz from …". */
  quality?: string | null;
}

/** An add-on as Settings shows it. Its address is never sent to the screen, only its host. */
export interface AddonView {
  id: string;
  name: string;
  version: string;
  host: string;
  enabled: boolean;
  picked_quality: string | null;
  quality_options: { value: string; label: string }[];
  allow_downloads: boolean;
}

/** One song from an add-on's search. */
export interface AddonRow {
  addon_id: string;
  addon_name: string;
  id: string;
  title: string;
  artist: string;
  album: string;
  duration_ms: number;
  artwork: string | null;
  lossless: boolean;
  hi_res: boolean;
}

export interface Album {
  id: number;
  title: string;
  artist: string;
  year: number | null;
  art: string | null;
  track_count: number;
  duration_ms: number;
}

export interface ScanProgress {
  folder: string;
  seen: number;
  added: number;
  updated: number;
  removed: number;
  failed: number;
  done: boolean;
}

export interface PlayerState {
  status: PlaybackStatus;
  track: Track | null;
  position_ms: number;
  /** 0 to 1. */
  volume: number;
  shuffle: boolean;
  repeat: Repeat;
  queue_index: number | null;
  queue_len: number;
  error: string | null;
  /** Goes up each time something goes wrong, so the same message twice still shows. */
  error_id: number;
  /** The current song is being fetched before it can play. */
  loading: boolean;
  sleep_timer: SleepTimer | null;
}

export type SleepTimer =
  | { kind: "at"; ends_at_ms: number }
  | { kind: "end_of_track" };

export interface QueueView {
  tracks: Track[];
  /** How many of `tracks` are the listener's own. The rest are similar songs Melo added. */
  own: number;
  index: number | null;
  /** Places in `tracks` whose file is gone from this computer. */
  missing?: number[];
}

/** What similar songs are doing, or why there are none. */
export interface SimilarView {
  status:
    | "off"
    | "room"
    | "offline"
    | "repeat"
    | "sleep"
    | "file"
    | "waiting"
    | "looking"
    | "ready"
    | "failed"
    | "nothing";
  /** The title of the song they are like. */
  like: string | null;
}

export const emptyPlayerState: PlayerState = {
  status: "stopped",
  track: null,
  position_ms: 0,
  volume: 1,
  shuffle: false,
  repeat: "off",
  queue_index: null,
  queue_len: 0,
  error: null,
  error_id: 0,
  loading: false,
  sleep_timer: null,
};

export type LyricsSource = "lrclib" | "you_tube_music" | "file" | "netease";

export interface LyricWord {
  start_ms: number;
  text: string;
}

export interface LyricLine {
  start_ms: number;
  text: string;
  words?: LyricWord[];
}

export interface Lyrics {
  source: LyricsSource;
  synced: LyricLine[];
  plain: string | null;
  instrumental: boolean;
  credit: string | null;
}

/** One set of lyrics found for a song, offered when the automatic choice is wrong. */
export interface LyricsCandidate {
  id: string;
  /** The song these lyrics were written down for, as the source names it. */
  title: string;
  artist: string;
  album: string | null;
  /** 0 when the source doesn't say. */
  duration_ms: number;
  lyrics: Lyrics;
}

export type MeloLink =
  | { kind: "together"; code: string; server: string | null }
  | { kind: "play"; video_id: string }
  | { kind: "browse"; browse_id: string }
  | { kind: "search"; query: string };

export interface CrashInfo {
  /** Unix seconds. */
  at: number;
  summary: string;
}

export interface UpdateInfo {
  version: string;
  notes: string | null;
}

export interface UpdateState {
  configured: boolean;
  available: UpdateInfo | null;
}

export interface BetaStatus {
  /** This build can update itself and knows the update service, so it can join. */
  offered: boolean;
  /** This computer has joined with a code. */
  joined: boolean;
  /** The running Melo is itself a beta. */
  prerelease: boolean;
}

/** A name that may link to a page, such as an artist credited on a song. */
export interface YouTubeLink {
  name: string;
  browse_id: string | null;
}

/** Where a YouTube Music page lives. */
export interface YouTubeBrowse {
  browse_id: string;
  params: string | null;
}

/** A song (or music video) found on YouTube Music. */
export interface YouTubeSong {
  video_id: string;
  title: string;
  artist: string;
  artists: YouTubeLink[];
  album: string | null;
  album_id: string | null;
  /** 0 when YouTube Music doesn't say. */
  duration_ms: number;
  thumbnail: string | null;
  explicit: boolean;
  set_video_id: string | null;
  /** Whether it is in the account's liked songs; null when YouTube Music didn't say. */
  liked: boolean | null;
}

/** How a like sent to YouTube Music went. */
export interface LikeAnswer {
  video_id: string;
  /** What was asked for. */
  wanted: boolean;
  /** Whether the song is liked now; null when nobody could say. */
  liked: boolean | null;
  problem: AccountProblem | null;
}

/** Why a change to the account didn't go through. */
export type AccountProblem = "no_answer" | "signed_out" | "refused";

/** One of the account's playlists, as "Add to playlist" lists it. */
export interface PlaylistChoice {
  playlist_id: string;
  title: string;
  subtitle: string | null;
  thumbnail: string | null;
  /** The song being added is in it already. */
  has_song: boolean;
}

export type YouTubePrivacy = "private" | "unlisted" | "public";

/** A song's place in a playlist; the same song can be in it twice. */
export interface PlaylistEntry {
  playlist_id: string;
  video_id: string;
  set_video_id: string;
}

export interface RemovalNews {
  entry: PlaylistEntry;
  /** "sent" means too late to undo; "failed" that the song is still there. */
  state: "sent" | "done" | "failed";
  problem: AccountProblem | null;
}

export type YouTubeCardKind =
  | "album"
  | "artist"
  | "playlist"
  | "profile"
  | "category";

/** An album, artist, playlist or mood shown as a tile or a row. */
export interface YouTubeCard {
  kind: YouTubeCardKind;
  title: string;
  subtitle: string | null;
  thumbnail: string | null;
  browse: YouTubeBrowse;
  /** Plays it without opening it, when there is one. */
  play_playlist_id: string | null;
  explicit: boolean;
  /** A mood's accent colour, as 0xAARRGGBB. */
  color: number | null;
  /** A playlist of the account's own, which it can rename and delete. */
  own?: boolean;
}

export type YouTubeItem =
  | ({ type: "song" } & YouTubeSong)
  | ({ type: "card" } & YouTubeCard);

export interface YouTubeShelf {
  title: string | null;
  strapline: string | null;
  style: "list" | "carousel" | "grid";
  items: YouTubeItem[];
  more: YouTubeBrowse | null;
  continuation: string | null;
}

export interface YouTubeHeader {
  title: string;
  subtitle: string | null;
  second_subtitle: string | null;
  description: string | null;
  thumbnail: string | null;
  artists: YouTubeLink[];
  play_playlist_id: string | null;
  radio_playlist_id: string | null;
  shuffle_playlist_id: string | null;
  /** A playlist of the account's own. */
  own?: boolean;
}

export type YouTubePageKind =
  | "album"
  | "artist"
  | "playlist"
  | "home"
  | "category"
  | "library"
  | "other";

export interface YouTubePage {
  kind: YouTubePageKind;
  header: YouTubeHeader | null;
  chips: YouTubeCard[];
  shelves: YouTubeShelf[];
  continuation: string | null;
}

export interface YouTubeMore {
  shelves: YouTubeShelf[];
  items: YouTubeItem[];
  continuation: string | null;
}

export type YouTubeSearchFilter =
  | "songs"
  | "videos"
  | "albums"
  | "artists"
  | "playlists";

export interface YouTubeAccount {
  name: string;
  handle: string | null;
  photo: string | null;
  auth_user: number;
  page_id: string | null;
  selected: boolean;
}

export interface YouTubeSession {
  signed_in: boolean;
  account: YouTubeAccount | null;
}

export type YouTubeAction = "play" | "play_next" | "enqueue";

export interface DownloadProgress {
  video_id: string;
  received: number;
  total: number | null;
}

/** A song from Spotify. It plays through its match on YouTube Music. */
export interface SpotifySong {
  /** `spotify:track:…` */
  uri: string;
  title: string;
  artists: string[];
  album: string | null;
  album_uri: string | null;
  /** 0 when Spotify doesn't say. */
  duration_ms: number;
  cover: string | null;
  explicit: boolean;
  isrc: string | null;
}

export interface SpotifyPlaylist {
  /** `spotify:playlist:…` */
  uri: string;
  name: string;
  description: string | null;
  cover: string | null;
  owner: string | null;
  /** How many songs it holds, 0 when unknown. */
  length: number;
}

export interface SpotifySession {
  signed_in: boolean;
  /** The account's id. */
  username: string | null;
  /** The name Spotify shows for the account. */
  display_name: string | null;
}

/** Where signing in to Spotify stands. */
export type SpotifySignIn =
  | { step: "done"; username: string }
  | { step: "needs_code"; length: number };

export interface SpotifySearch {
  songs: SpotifySong[];
  playlists: SpotifyPlaylist[];
}

export interface SpotifyPlaylistPage {
  /** With the first part only. */
  playlist: SpotifyPlaylist | null;
  songs: SpotifySong[];
  /** Where the next part starts, when there is one. */
  next: number | null;
}

/** The side panels beside the content. */
export type Panel = "queue" | "lyrics";

// Melo Together. The room's own parts come from the server and are camelCase.

export interface RoomTrack {
  videoId: string;
  title: string;
  artist: string;
  album: string;
  thumbnailUrl?: string | null;
  durationMs?: number | null;
  fromAutoplay: boolean;
  addedBy?: string | null;
}

export interface RoomMember {
  memberId: string;
  userId: string;
  displayName: string;
  avatarUrl: string | null;
  isHost: boolean;
  connected: boolean;
  joinedAtMs: number;
  lastSeenMs: number;
}

export interface RoomPlayback {
  seq: number;
  track: RoomTrack | null;
  queueSeq: number;
  queueIndex: number;
  isPlaying: boolean;
  positionMs: number;
  anchorMs: number;
}

export interface RoomQueue {
  seq: number;
  index: number;
  items: RoomTrack[];
}

export type RoomConnection = "offline" | "connecting" | "live";

export interface RoomState {
  code: string | null;
  server: string | null;
  name: string;
  discoverable: boolean;
  you: RoomMember | null;
  members: RoomMember[];
  max_members: number;
  host_only_control: boolean;
  guests_can_queue: boolean;
  playback: RoomPlayback;
  queue: RoomQueue;
  connection: RoomConnection;
  clock_synced: boolean;
  round_trip_ms: number;
  error: string | null;
}

export const emptyRoom: RoomState = {
  code: null,
  server: null,
  name: "",
  discoverable: false,
  you: null,
  members: [],
  max_members: 5,
  host_only_control: true,
  guests_can_queue: true,
  playback: {
    seq: 0,
    track: null,
    queueSeq: 0,
    queueIndex: -1,
    isPlaying: false,
    positionMs: 0,
    anchorMs: 0,
  },
  queue: { seq: 0, index: -1, items: [] },
  connection: "offline",
  clock_synced: false,
  round_trip_ms: 0,
  error: null,
};

export interface RoomPreview {
  code: string;
  hostName: string;
  memberCount: number;
  maxMembers: number;
  isFull: boolean;
  name: string;
  isPlaying: boolean;
  trackTitle: string | null;
  trackArtist: string | null;
  members: { displayName: string; avatarUrl: string | null; isHost: boolean }[];
}

export interface RoomListing {
  code: string;
  name: string;
  hostName: string;
  memberCount: number;
  maxMembers: number;
  isPlaying: boolean;
  trackTitle: string | null;
  trackArtist: string | null;
}

export type RoomNotice =
  | { kind: "joined" | "left" | "new_host"; value: string }
  | { kind: "added"; value: { by: string; title: string; more: number } }
  | {
      kind:
        | "you_are_host"
        | "added_to_room"
        | "queue_full"
        | "host_controls"
        | "not_shareable"
        | "room_back";
    };

export type RoomEndReason = "ended" | "removed" | "gone";

export interface TogetherLinks {
  web: string;
  app: string;
}

// Scrobbling.

export type ScrobbleService = "lastfm" | "librefm" | "listenbrainz";

export interface ScrobbleServiceInfo {
  service: ScrobbleService;
  label: string;
  /** Signs in on the service's website; otherwise with a token. */
  web_sign_in: boolean;
  /** This build carries a key for it. */
  has_key: boolean;
}

export interface ScrobbleAccount {
  service: ScrobbleService;
  label: string;
  username: string;
  enabled: boolean;
  /** Listens waiting to be sent. */
  pending: number;
}

// Downloads: songs saved to play without the network.

export type DownloadState = "queued" | "done" | "failed";

export interface Download {
  /** `ytm:track:<video id>` or `spotify:track:<id>` */
  id: string;
  video_id: string | null;
  spotify_uri: string | null;
  title: string;
  artist: string;
  album: string | null;
  duration_ms: number;
  art_url: string | null;
  art: string | null;
  path: string | null;
  size_bytes: number;
  lyrics: string | null;
  gain_db: number | null;
  state: DownloadState;
  error: string | null;
  added_at: number;
}

export interface SavingProgress {
  id: string;
  received: number;
  total: number | null;
}

/** Something pinned to the sidebar and Speed Dial: enough to show it and open it. */
export type PinItem =
  | {
      source: "youtube";
      kind: YouTubeCardKind;
      title: string;
      subtitle: string | null;
      art_url: string | null;
      browse: YouTubeBrowse;
      play_playlist_id: string | null;
    }
  | {
      source: "spotify";
      kind: "playlist";
      title: string;
      subtitle: string | null;
      art_url: string | null;
      playlist: SpotifyPlaylist;
    }
  | {
      source: "local";
      kind: "album";
      title: string;
      subtitle: string | null;
      art: string | null;
      album_id: number;
    };

export interface Pin {
  key: string;
  item: PinItem;
}

/** A song from the play log: the track as it played, when, and how often. */
export interface Play {
  key: string;
  item: Track;
  /** Seconds since 1970. */
  played_at: number;
  count: number;
}
