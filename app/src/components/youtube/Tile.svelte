<script lang="ts">
  import MediaTile from "../MediaTile.svelte";
  import { plainSong, youtube } from "../../lib/youtube.svelte";
  import { t } from "../../lib/i18n.svelte";
  import { likes } from "../../lib/likes.svelte";
  import { copy, type MenuEntry } from "../../lib/menu.svelte";
  import { pinEntry, youtubePin } from "../../lib/pins.svelte";
  import type { YouTubeItem } from "../../lib/types";
  import type { CoverFallback } from "../../lib/cover-fallback";

  /** A YouTube Music album, artist, playlist or song as a tile. */
  let { item, onplay }: { item: YouTubeItem; onplay?: () => void } = $props();

  const round = $derived(item.type === "card" && (item.kind === "artist" || item.kind === "profile"));
  const subtitle = $derived(item.type === "song" ? item.artist : item.subtitle);
  const fallback = $derived<CoverFallback | undefined>(
    item.type === "song" ? { video: item.video_id } : item.kind === "category" ? undefined : { browse: item.browse },
  );
  const playable = $derived(item.type === "song" || item.play_playlist_id != null);

  function open() {
    if (item.type === "card") youtube.open(item.browse);
    else onplay?.();
  }

  function play() {
    if (item.type === "song") onplay?.();
    else if (item.play_playlist_id) void youtube.playPlaylist(item.play_playlist_id, "play");
  }

  function entries(): MenuEntry[] {
    const list: MenuEntry[] = [];
    if (playable) list.push({ label: t("Play"), icon: "play", run: play });
    if (item.type === "card") {
      const browse = item.browse;
      list.push({ label: t("Open"), icon: "forward", run: () => youtube.open(browse) });
      if (item.play_playlist_id) {
        const id = item.play_playlist_id;
        list.push({ label: t("Shuffle"), icon: "shuffle", run: () => void youtube.playPlaylist(id, "play", true) });
        list.push({ label: t("Add to queue"), icon: "plus", run: () => void youtube.playPlaylist(id, "enqueue") });
      }
      const p = youtubePin(item);
      if (p) list.push(pinEntry(p));
      list.push({
        label: t("Copy link"),
        icon: "link",
        divider: !p,
        run: () => copy(`https://music.youtube.com/browse/${browse.browse_id}`),
      });
    } else {
      const song = plainSong(item);
      list.push({ label: t("Play next"), icon: "playNext", run: () => void youtube.play([song], "play_next") });
      list.push({ label: t("Add to queue"), icon: "plus", run: () => void youtube.play([song], "enqueue") });
      list.push({ label: t("Start a radio from this song"), icon: "radio", run: () => void youtube.radio(song) });
      list.push(likes.entry({ id: song.video_id, title: song.title }, song.liked));
      list.push({
        label: t("Copy link"),
        icon: "link",
        divider: true,
        run: () => copy(`https://music.youtube.com/watch?v=${song.video_id}`),
      });
    }
    return list;
  }
</script>

<MediaTile
  title={item.title}
  {subtitle}
  url={item.thumbnail}
  {fallback}
  {round}
  explicit={item.explicit}
  onopen={open}
  onplay={playable ? play : undefined}
  menu={entries}
/>
