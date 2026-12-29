<script lang="ts">
  import SongRow from "../youtube/SongRow.svelte";
  import { playerStore } from "../../lib/player.svelte";
  import { spotify } from "../../lib/spotify.svelte";
  import { downloads } from "../../lib/downloads.svelte";
  import type { SpotifySong, YouTubeSong } from "../../lib/types";

  // The same row as YouTube Music's, so both libraries look and work alike.
  let {
    song,
    number = null,
    showArt = true,
    showAlbum = true,
    onplay,
  }: {
    song: SpotifySong;
    number?: number | null;
    showArt?: boolean;
    showAlbum?: boolean;
    /** Plays the song with the rest of its list after it. */
    onplay: () => void;
  } = $props();

  const shown = $derived<YouTubeSong>({
    video_id: song.uri,
    title: song.title,
    artist: song.artists.join(", "),
    artists: song.artists.map((name) => ({ name, browse_id: null })),
    album: song.album,
    album_id: null,
    duration_ms: song.duration_ms,
    thumbnail: song.cover,
    explicit: song.explicit,
    set_video_id: null,
    liked: null,
  });
</script>

<SongRow
  song={shown}
  {number}
  {showArt}
  {showAlbum}
  {onplay}
  playing={playerStore.state.track?.spotify_uri === song.uri}
  onplaynext={() => spotify.play([song], "play_next")}
  onenqueue={() => spotify.play([song], "enqueue")}
  onradio={null}
  saveId={song.uri}
  ondownload={() => downloads.spotify([song])}
/>
