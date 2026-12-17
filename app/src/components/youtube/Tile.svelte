<script lang="ts">
  import Icon from "../Icon.svelte";
  import { youtube } from "../../lib/youtube.svelte";
  import type { YouTubeItem } from "../../lib/types";

  /** An album, artist, playlist or song shown as a square tile. */
  let { item, onplay }: { item: YouTubeItem; onplay?: () => void } = $props();

  const round = $derived(item.type === "card" && item.kind === "artist");
  const subtitle = $derived(item.type === "song" ? item.artist : item.subtitle);

  function open() {
    if (item.type === "card") youtube.open(item.browse);
    else onplay?.();
  }

  function play() {
    if (item.type === "song") onplay?.();
    else if (item.play_playlist_id) void youtube.playPlaylist(item.play_playlist_id, "play");
  }

  let failed = $state(false);
  $effect.pre(() => {
    void item.thumbnail;
    failed = false;
  });
  const playable = $derived(item.type === "song" || item.play_playlist_id != null);
</script>

<div class="tile">
  <button class="open" onclick={open} title={item.title}>
    <span class="art" class:round>
      {#if item.thumbnail && !failed}
        <img
          src={item.thumbnail}
          alt=""
          loading="lazy"
          referrerpolicy="no-referrer"
          onerror={() => (failed = true)}
        />
      {:else}
        <Icon name={item.type === "card" && item.kind === "artist" ? "user" : "note"} size={32} />
      {/if}
    </span>
    <span class="title">
      {item.title}
      {#if item.explicit}<span class="explicit" title="Explicit">E</span>{/if}
    </span>
    {#if subtitle}<span class="sub">{subtitle}</span>{/if}
  </button>
  {#if playable && !round}
    <button class="play" title="Play {item.title}" onclick={play}><Icon name="play" size={20} /></button>
  {/if}
</div>

<style>
  .tile {
    position: relative;
    min-width: 0;
  }

  .open {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    width: 100%;
    padding: var(--space-2);
    border: none;
    border-radius: var(--radius-lg);
    background: transparent;
    color: inherit;
    text-align: left;
    cursor: pointer;
  }

  .open:hover {
    background: var(--surface-2);
  }

  .art {
    display: grid;
    place-items: center;
    aspect-ratio: 1;
    width: 100%;
    border-radius: var(--radius-md);
    overflow: hidden;
    background: var(--surface-3);
    color: var(--text-muted);
    margin-bottom: var(--space-1);
  }

  .art.round {
    border-radius: 50%;
  }

  .art img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .title {
    font-weight: var(--weight-medium);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .sub {
    color: var(--text-muted);
    font-size: var(--text-sm);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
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

  .play {
    position: absolute;
    top: calc(var(--space-2) + 8px);
    right: calc(var(--space-2) + 8px);
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    border: none;
    border-radius: 50%;
    background: var(--accent);
    color: var(--on-accent);
    box-shadow: var(--shadow-1);
    cursor: pointer;
    opacity: 0;
    transform: translateY(4px);
    transition:
      opacity var(--duration-fast) var(--ease-standard),
      transform var(--duration-fast) var(--ease-standard);
  }

  .tile:hover .play,
  .play:focus-visible {
    opacity: 1;
    transform: none;
  }
</style>
