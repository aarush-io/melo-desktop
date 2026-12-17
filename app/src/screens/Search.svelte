<script lang="ts">
  import Icon from "../components/Icon.svelte";
  import { duration } from "../lib/format";
  import { playerStore } from "../lib/player.svelte";
  import { searchStore as s } from "../lib/search.svelte";
  import type { YouTubeSong } from "../lib/types";

  /** Bumped by the app to put the cursor in the search box. */
  let { focus = 0 }: { focus?: number } = $props();

  let input: HTMLInputElement | undefined = $state();
  $effect(() => {
    void focus;
    input?.focus();
    input?.select();
  });

  /** YouTube songs are saved as `<video id>.m4a`, which tells which one is playing. */
  const nowPath = $derived(playerStore.state.track?.path ?? "");
  function isNow(song: YouTubeSong): boolean {
    return /[\\/]([A-Za-z0-9_-]{11})\.m4a$/.exec(nowPath)?.[1] === song.video_id;
  }

  function submit(e: SubmitEvent) {
    e.preventDefault();
    void s.search(s.query);
  }

  function onrowkey(e: KeyboardEvent, song: YouTubeSong) {
    if (e.key === "Enter") {
      e.preventDefault();
      void s.play(song, "play");
    }
  }
</script>

<section class="search">
  <form class="box" onsubmit={submit} role="search">
    <Icon name="search" size={20} />
    <input
      bind:this={input}
      bind:value={s.query}
      type="search"
      placeholder="Search YouTube Music"
      aria-label="Search YouTube Music"
      autocomplete="off"
      spellcheck="false"
    />
    {#if s.searching}
      <span class="spinner" aria-label="Searching"></span>
    {/if}
  </form>

  {#if s.error}
    <p class="error" role="alert">{s.error}</p>
  {/if}

  {#if s.results.length > 0}
    <h2>Songs</h2>
    <div class="list">
      {#each s.results as song, i (song.video_id)}
        {@const progress = s.loading[song.video_id]}
        {@const busy = song.video_id in s.loading}
        <div class="row" class:now={isNow(song)} class:busy>
          <button
            class="main"
            data-result={i}
            ondblclick={() => s.play(song, "play")}
            onkeydown={(e) => onrowkey(e, song)}
            title="Double-click to play"
          >
            <span class="thumb">
              {#if song.thumbnail}
                <img src={song.thumbnail} alt="" loading="lazy" referrerpolicy="no-referrer" />
              {:else}
                <Icon name="note" size={18} />
              {/if}
              {#if busy}
                <span class="thumb-busy">
                  {progress == null ? "…" : `${Math.round(progress * 100)}%`}
                </span>
              {/if}
            </span>
            <span class="meta">
              <span class="title">
                {song.title}
                {#if song.explicit}<span class="explicit" title="Explicit">E</span>{/if}
              </span>
              <span class="artist">{song.artist}</span>
            </span>
            <span class="album">{song.album ?? ""}</span>
            <span class="time">{song.duration_ms ? duration(song.duration_ms) : ""}</span>
          </button>
          <span class="actions">
            <button title="Play" disabled={busy} onclick={() => s.play(song, "play")}
              ><Icon name="play" size={16} /></button
            >
            <button title="Play next" disabled={busy} onclick={() => s.play(song, "play_next")}
              ><Icon name="playNext" size={18} /></button
            >
            <button title="Add to queue" disabled={busy} onclick={() => s.play(song, "enqueue")}
              ><Icon name="plus" size={18} /></button
            >
          </span>
        </div>
      {/each}
    </div>
  {:else if s.searched && !s.searching}
    <p class="muted">No songs found for “{s.searched}”.</p>
  {:else if !s.searching}
    <div class="empty">
      <Icon name="search" size={40} />
      <h2>Search YouTube Music</h2>
      <p>Songs play in Melo's own player, with no ads.</p>
    </div>
  {/if}
</section>

<style>
  .search {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .box {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: 0 var(--space-4);
    height: 48px;
    border-radius: var(--radius-pill);
    background: var(--surface-2);
    color: var(--text-muted);
    border: 1px solid var(--border);
  }

  .box:focus-within {
    border-color: var(--accent);
  }

  input {
    flex: 1;
    min-width: 0;
    border: none;
    outline: none;
    background: transparent;
    color: var(--text-primary);
    font: inherit;
    font-size: var(--text-md);
  }

  input::-webkit-search-cancel-button {
    display: none;
  }

  .spinner {
    width: 18px;
    height: 18px;
    border-radius: 50%;
    border: 2px solid var(--surface-3);
    border-top-color: var(--accent);
    animation: spin 0.8s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  h2 {
    font-size: var(--text-lg);
    margin: var(--space-2) 0 0;
  }

  .row {
    display: flex;
    align-items: center;
    border-radius: var(--radius-md);
  }

  .row:hover,
  .row:focus-within {
    background: var(--surface-2);
  }

  .row.now .title {
    color: var(--accent);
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

  .thumb {
    position: relative;
    flex: none;
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    border-radius: var(--radius-sm);
    overflow: hidden;
    background: var(--surface-3);
    color: var(--text-muted);
  }

  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .thumb-busy {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    background: rgb(0 0 0 / 55%);
    color: #fff;
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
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

  .explicit {
    display: inline-grid;
    place-items: center;
    width: 16px;
    height: 16px;
    margin-left: var(--space-1);
    border-radius: 3px;
    background: var(--surface-3);
    color: var(--text-secondary);
    font-size: 10px;
    font-weight: var(--weight-bold);
    vertical-align: 2px;
  }

  .artist,
  .album,
  .time,
  .muted {
    color: var(--text-muted);
    font-size: var(--text-sm);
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
  .row:focus-within .actions {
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

  .actions button:hover:not(:disabled) {
    background: var(--surface-3);
    color: var(--text-primary);
  }

  .actions button:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .error {
    padding: var(--space-3) var(--space-4);
    border-radius: var(--radius-md);
    background: color-mix(in srgb, #e5484d 15%, transparent);
    margin: 0;
  }

  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-7) 0;
    color: var(--text-muted);
    text-align: center;
  }

  .empty h2 {
    color: var(--text-primary);
  }

  .empty p {
    margin: 0;
  }
</style>
