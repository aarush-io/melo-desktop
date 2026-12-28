<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { player } from "../lib/api";
  import { duration } from "../lib/format";
  import { playerStore } from "../lib/player.svelte";
  import type { Track } from "../lib/types";
  import Cover from "./Cover.svelte";
  import { songFallback } from "../lib/cover-fallback";
  import Icon from "./Icon.svelte";
  import SongRows from "./SongRows.svelte";

  let {
    tracks,
    showArt = true,
    showAlbum = true,
    numbered = false,
    onplay,
  }: {
    tracks: Track[];
    showArt?: boolean;
    showAlbum?: boolean;
    numbered?: boolean;
    /** Plays the list from `index`. */
    onplay: (index: number) => void;
  } = $props();

  const nowId = $derived(playerStore.state.track?.id ?? null);
</script>

<SongRows items={tracks}>
  {#snippet row(track, i)}
    <div class="row" class:now={track.id === nowId}>
      <button class="main" onclick={() => onplay(i)} title={t("Play")}>
        {#if numbered}
          <span class="no">{track.track_no ?? i + 1}</span>
        {/if}
        {#if showArt}
          <Cover art={track.art} url={track.art_url} fallback={songFallback(track)} size={40} />
        {/if}
        <span class="meta">
          <span class="title">{track.title}</span>
          <span class="artist">{track.artist}</span>
        </span>
        {#if showAlbum}
          <span class="album">{track.album ?? ""}</span>
        {/if}
        <span class="time">{track.duration_ms ? duration(track.duration_ms) : ""}</span>
      </button>
      <span class="actions">
        <button title={t("Play")} onclick={() => onplay(i)}><Icon name="play" size={16} /></button>
        <button title={t("Play next")} onclick={() => player.playNext([track.id])}
          ><Icon name="playNext" size={18} /></button
        >
        <button title={t("Add to queue")} onclick={() => player.enqueue([track.id])}
          ><Icon name="plus" size={18} /></button
        >
      </span>
    </div>
  {/snippet}
</SongRows>

<style>
  .row {
    display: flex;
    align-items: center;
    border-radius: var(--radius-md);
  }

  .row:hover {
    background: var(--surface-2);
  }

  /* The song playing stands out by its row and weight, not by the accent colour, which
     can fade into a bright cover behind Glass. */
  .row.now {
    background: var(--surface-3);
  }

  .row.now .title {
    color: var(--text-primary);
    font-weight: var(--weight-bold);
  }

  button {
    border: none;
    background: transparent;
    color: inherit;
    cursor: pointer;
  }

  .main {
    flex: 1;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
    min-width: 0;
    text-align: left;
  }

  .no {
    width: 24px;
    text-align: right;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }

  .meta {
    flex: 2;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .title,
  .artist,
  .album {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .title {
    font-weight: var(--weight-medium);
  }

  .artist,
  .album,
  .time {
    color: var(--text-muted);
    font-size: var(--text-sm);
  }

  .row.now .artist,
  .row.now .album,
  .row.now .time {
    color: var(--text-secondary);
  }

  .album {
    flex: 1.4;
    min-width: 0;
  }

  .time {
    font-variant-numeric: tabular-nums;
  }

  .actions {
    display: flex;
    gap: var(--space-1);
    padding-right: var(--space-2);
    visibility: hidden;
  }

  .row:hover .actions,
  .actions:focus-within {
    visibility: visible;
  }

  .actions button {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: var(--radius-pill);
    color: var(--text-secondary);
  }

  .actions button:hover {
    background: var(--surface-3);
    color: var(--text-primary);
  }
</style>
