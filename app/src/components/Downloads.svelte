<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";
  import SongRow from "./youtube/SongRow.svelte";
  import { artUrl } from "../lib/api";
  import { downloads } from "../lib/downloads.svelte";
  import { size } from "../lib/format";
  import { playerStore } from "../lib/player.svelte";
  import type { Download, YouTubeSong } from "../lib/types";

  // Saved songs, newest first, in the same rows as everywhere else.
  const saved = $derived(downloads.list.filter((d) => d.state === "done"));
  const waiting = $derived(downloads.list.filter((d) => d.state !== "done"));
  const ids = $derived(saved.map((d) => d.id));
  const total = $derived(saved.reduce((sum, d) => sum + d.size_bytes, 0));

  function shown(d: Download): YouTubeSong {
    return {
      video_id: d.video_id ?? d.id,
      title: d.title,
      artist: d.artist,
      artists: [{ name: d.artist, browse_id: null }],
      album: d.album,
      album_id: null,
      duration_ms: d.duration_ms,
      thumbnail: artUrl(d.art) ?? d.art_url,
      explicit: false,
      set_video_id: null,
      liked: null,
    };
  }

  function now(d: Download): boolean {
    const t = playerStore.state.track;
    if (!t) return false;
    return d.spotify_uri ? t.spotify_uri === d.spotify_uri : t.video_id === d.video_id;
  }
</script>

{#if downloads.error}
  <p class="error-box" role="alert">{downloads.error}</p>
{/if}

{#if downloads.list.length === 0}
  <div class="empty-state">
    <Icon name="download" size={40} />
    <h2>{t("No downloads yet")}</h2>
    <p>
      {t("Download songs, albums or playlists from YouTube Music or Spotify to play them without the network. Melo saves their covers and words too.")}
    </p>
  </div>
{:else}
  {#if saved.length > 0}
    <div class="bar">
      <span class="quiet">{saved.length} {saved.length === 1 ? "song" : "songs"}, {size(total)}</span>
      <button class="primary" onclick={() => downloads.play(ids, 0)}
        ><Icon name="play" size={18} /> {t("Play")}</button
      >
    </div>
    <div class="songs">
      {#each saved as d, i (d.id)}
        <SongRow
          song={shown(d)}
          saveId={d.id}
          likeId={d.spotify_uri ? null : d.video_id}
          playing={now(d)}
          onplay={() => downloads.play(ids, i)}
          onplaynext={() => downloads.play([d.id], 0, "play_next")}
          onenqueue={() => downloads.play([d.id], 0, "enqueue")}
          onradio={null}
        />
      {/each}
    </div>
  {/if}

  {#if waiting.length > 0}
    <h2 class="section-title">{t("Waiting")}</h2>
    <div class="songs">
      {#each waiting as d (d.id)}
        <div class="waiting">
          <SongRow
            song={shown(d)}
            saveId={d.id}
            likeId={d.spotify_uri ? null : d.video_id}
            playing={false}
            onplay={() => {}}
            onplaynext={() => {}}
            onenqueue={() => {}}
            onradio={null}
            ondownload={() => downloads.retry(d.id)}
          />
          {#if d.state === "failed"}
            <span class="failed" title={d.error ?? ""}>{t("Failed")}</span>
            <button class="icon-button" title={t("Remove")} onclick={() => downloads.remove(d.id)}
              ><Icon name="trash" size={16} /></button
            >
          {/if}
        </div>
      {/each}
    </div>
  {/if}
{/if}

<style>
  .bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
  }

  .songs {
    display: flex;
    flex-direction: column;
  }

  .waiting {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .waiting > :global(.row) {
    flex: 1;
    min-width: 0;
  }

  .failed {
    color: var(--danger);
    font-size: var(--text-sm);
  }

  .icon-button {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border: none;
    border-radius: var(--radius-pill);
    background: transparent;
    color: var(--text-secondary);
    cursor: pointer;
  }

  .icon-button:hover {
    background: var(--surface-3);
  }
</style>
