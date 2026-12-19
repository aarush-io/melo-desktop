<script lang="ts">
  import MediaTile from "../MediaTile.svelte";
  import { youtube } from "../../lib/youtube.svelte";
  import type { YouTubeItem } from "../../lib/types";

  /** A YouTube Music album, artist, playlist or song as a tile. */
  let { item, onplay }: { item: YouTubeItem; onplay?: () => void } = $props();

  const round = $derived(item.type === "card" && (item.kind === "artist" || item.kind === "profile"));
  const subtitle = $derived(item.type === "song" ? item.artist : item.subtitle);
  const playable = $derived(item.type === "song" || item.play_playlist_id != null);

  function open() {
    if (item.type === "card") youtube.open(item.browse);
    else onplay?.();
  }

  function play() {
    if (item.type === "song") onplay?.();
    else if (item.play_playlist_id) void youtube.playPlaylist(item.play_playlist_id, "play");
  }
</script>

<MediaTile
  title={item.title}
  {subtitle}
  url={item.thumbnail}
  {round}
  explicit={item.explicit}
  onopen={open}
  onplay={playable ? play : undefined}
/>
