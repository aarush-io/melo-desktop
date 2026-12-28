<script lang="ts">
  import { untrack } from "svelte";
  import { t } from "../../lib/i18n.svelte";
  import { searchFor } from "../../lib/search.svelte";
  import Cover from "../Cover.svelte";
  import Icon from "../Icon.svelte";
  import ListBar from "../ListBar.svelte";
  import SpotifySongs from "./SpotifySongs.svelte";
  import { downloads } from "../../lib/downloads.svelte";
  import { albumLength } from "../../lib/format";
  import { spotify, spotifyList } from "../../lib/spotify.svelte";
  import type { SongList } from "../../lib/song-list.svelte";
  import type { SpotifyPlaylist, SpotifyPlaylistPage, SpotifySong } from "../../lib/types";

  /** An open Spotify playlist, laid out like an album or a YouTube Music playlist. */
  let { page, back }: { page: SpotifyPlaylistPage & { playlist: SpotifyPlaylist }; back: string } = $props();

  let list = $state.raw<SongList<SpotifySong> | null>(null);
  $effect.pre(() => {
    const next = page.songs.length > 0 ? untrack(() => spotifyList(page.playlist, page)) : null;
    list = next;
    return () => next?.close();
  });
  const songs = $derived(list?.items ?? []);
  const total = $derived(songs.reduce((sum, s) => sum + s.duration_ms, 0));
  const count = $derived(list?.done ? songs.length : page.playlist.length || songs.length);
  // How many of the songs are saved, or still saving.
  const saves = $derived(songs.map((song) => downloads.of(song.uri)));
  const savedCount = $derived(saves.filter((d) => d?.state === "done").length);
  const savingCount = $derived(saves.filter((d) => d?.state === "queued").length);
</script>

<button class="back-button" onclick={() => spotify.close()}><Icon name="back" size={18} /> {back}</button>
<header class="detail-head">
  <div class="art"><Cover art={null} url={page.playlist.cover} size={200} label={page.playlist.name} /></div>
  <div class="detail-info">
    <span class="kind-label">{t("Spotify playlist")}</span>
    <h1>{page.playlist.name}</h1>
    {#if page.playlist.owner}<p class="detail-by">{page.playlist.owner}</p>{/if}
    {#if page.playlist.description}<p class="detail-sub">{page.playlist.description}</p>{/if}
    <p class="detail-sub">{list && !list.done ? t("{count} songs", { count: count.toLocaleString() }) : albumLength(count, total)}</p>
    <div class="detail-actions">
      <button class="primary" disabled={songs.length === 0} onclick={() => list?.playAll("play")}
        ><Icon name="play" size={18} /> {t("Play")}</button
      >
      <button
        class="secondary"
        disabled={songs.length === 0}
        onclick={() => list?.playAll("shuffle")}
        ><Icon name="shuffle" size={18} /> {t("Shuffle")}</button
      >
      <button class="secondary" disabled={songs.length === 0} onclick={() => list?.playAll("enqueue")}
        ><Icon name="plus" size={18} /> {t("Add to queue")}</button
      >
      {#if list?.done && savedCount === songs.length}
        <button class="secondary" disabled><Icon name="check" size={18} /> {t("Downloaded")}</button>
      {:else if savingCount > 0}
        <button class="secondary" disabled
          ><Icon name="download" size={18} />
          {t("Downloading {done} of {count}", { done: savedCount, count: songs.length })}</button
        >
      {:else}
        <button class="secondary" disabled={songs.length === 0} onclick={async () => list && downloads.spotify(await list.all())}
          ><Icon name="download" size={18} /> {t("Download")}</button
        >
      {/if}
    </div>
  </div>
</header>
{#if songs.length === 0 && spotify.loading}
  <p class="quiet" role="status"><span class="spinner"></span> {t("Loading the songs…")}</p>
{:else if list}
  <ListBar {list} onsearch={(q) => searchFor(q, "spotify")} />
  <SpotifySongs {list} />
{/if}

<style>
  .art :global(.cover) {
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-1);
  }
</style>
