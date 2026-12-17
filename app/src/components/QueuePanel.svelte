<script lang="ts">
  import { player } from "../lib/api";
  import { duration } from "../lib/format";
  import { playerStore } from "../lib/player.svelte";
  import Cover from "./Cover.svelte";
  import Icon from "./Icon.svelte";

  let { onclose }: { onclose: () => void } = $props();

  const queue = $derived(playerStore.queue);
  const upNext = $derived(queue.index === null ? 0 : queue.tracks.length - queue.index - 1);

  let dragFrom = $state<number | null>(null);
  let dragOver = $state<number | null>(null);

  function drop(to: number) {
    if (dragFrom !== null && dragFrom !== to) void player.move(dragFrom, to);
    dragFrom = null;
    dragOver = null;
  }
</script>

<aside class="queue" aria-label="Queue">
  <header>
    <h2>Queue</h2>
    <span class="count">{upNext} up next</span>
    {#if queue.tracks.length > 0}
      <button class="text" onclick={() => player.clear()}>Clear</button>
    {/if}
    <button class="icon" title="Close" onclick={onclose}><Icon name="close" size={18} /></button>
  </header>

  {#if queue.tracks.length === 0}
    <p class="empty">Play an album or song and it shows up here.</p>
  {:else}
    <ol>
      {#each queue.tracks as track, i (i + ":" + track.id)}
        <li
          class:current={i === queue.index}
          class:played={queue.index !== null && i < queue.index}
          class:over={dragOver === i && dragFrom !== i}
          draggable="true"
          ondragstart={(e) => {
            dragFrom = i;
            e.dataTransfer?.setData("text/plain", String(i));
          }}
          ondragover={(e) => {
            e.preventDefault();
            dragOver = i;
          }}
          ondragend={() => {
            dragFrom = null;
            dragOver = null;
          }}
          ondrop={(e) => {
            e.preventDefault();
            drop(i);
          }}
        >
          <button class="row" ondblclick={() => player.jump(i)} title="Double-click to play">
            <Cover art={track.art} url={track.art_url} size={36} />
            <span class="meta">
              <span class="title">{track.title}</span>
              <span class="artist">{track.artist}</span>
            </span>
            <span class="time">{duration(track.duration_ms)}</span>
          </button>
          <button class="icon remove" title="Remove from queue" onclick={() => player.remove(i)}
            ><Icon name="close" size={16} /></button
          >
        </li>
      {/each}
    </ol>
  {/if}
</aside>

<style>
  .queue {
    grid-area: queue;
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--surface-1);
    border-left: 1px solid var(--border);
  }

  header {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-4) var(--space-3) var(--space-3) var(--space-4);
  }

  h2 {
    font-size: var(--text-lg);
  }

  .count {
    flex: 1;
    color: var(--text-muted);
    font-size: var(--text-sm);
  }

  .empty {
    padding: var(--space-4);
    color: var(--text-muted);
  }

  ol {
    list-style: none;
    margin: 0;
    padding: 0 var(--space-2) var(--space-4);
    overflow-y: auto;
  }

  li {
    display: flex;
    align-items: center;
    border-radius: var(--radius-md);
  }

  li:hover {
    background: var(--surface-2);
  }

  li.current {
    background: color-mix(in srgb, var(--accent) 16%, transparent);
  }

  li.played {
    opacity: 0.55;
  }

  li.over {
    box-shadow: inset 0 2px 0 var(--accent);
  }

  button {
    border: none;
    background: transparent;
    color: inherit;
    cursor: pointer;
  }

  .row {
    flex: 1;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2);
    min-width: 0;
    text-align: left;
  }

  .meta {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .title,
  .artist {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .artist,
  .time {
    color: var(--text-muted);
    font-size: var(--text-sm);
  }

  .time {
    font-variant-numeric: tabular-nums;
  }

  .icon {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: var(--radius-pill);
    color: var(--text-secondary);
  }

  .icon:hover {
    background: var(--surface-3);
    color: var(--text-primary);
  }

  .remove {
    visibility: hidden;
    margin-right: var(--space-1);
  }

  li:hover .remove,
  .remove:focus-visible {
    visibility: visible;
  }

  .text {
    padding: var(--space-1) var(--space-2);
    border-radius: var(--radius-sm);
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .text:hover {
    background: var(--surface-2);
    color: var(--text-primary);
  }
</style>
