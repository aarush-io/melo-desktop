<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { player } from "../lib/api";
  import { duration } from "../lib/format";
  import { playerStore } from "../lib/player.svelte";
  import Cover from "./Cover.svelte";
  import { songFallback } from "../lib/cover-fallback";
  import Icon from "./Icon.svelte";
  import PanelTabs from "./PanelTabs.svelte";
  import type { Panel } from "../lib/types";
  import { flip } from "svelte/animate";
  import { slide } from "svelte/transition";
  import { timing } from "../lib/motion";

  let { onclose, onpick }: { onclose: () => void; onpick: (panel: Panel) => void } = $props();

  const queue = $derived(playerStore.queue);
  // Each row keeps its key when the queue is reordered, so rows can glide to their new place.
  // The same song twice is told apart by which time it is.
  const keys = $derived.by(() => {
    const seen = new Map<string, number>();
    return queue.tracks.map((tr) => {
      const id = String(tr.id);
      const n = (seen.get(id) ?? 0) + 1;
      seen.set(id, n);
      return `${id}#${n}`;
    });
  });
  const missing = $derived(new Set(queue.missing));
  const upNext = $derived(queue.index === null ? 0 : queue.tracks.length - queue.index - 1);

  // Dragging is done with pointer events rather than the web's drag and drop, which the
  // Windows webview doesn't always deliver inside the queue.
  let dragFrom = $state<number | null>(null);
  let dragOver = $state<number | null>(null);
  let press: { index: number; y: number } | null = null;
  let justDragged = false;
  let list: HTMLOListElement | undefined = $state();

  function onpointerdown(e: PointerEvent, index: number) {
    if (e.button !== 0) return;
    press = { index, y: e.clientY };
  }

  function onpointermove(e: PointerEvent) {
    if (!press || !list) return;
    if (dragFrom === null) {
      if (Math.abs(e.clientY - press.y) < 6) return;
      dragFrom = press.index;
      window.getSelection()?.removeAllRanges();
    }
    // Scroll the list while the pointer is near its top or bottom.
    const box = list.getBoundingClientRect();
    if (e.clientY < box.top + 32) list.scrollBy({ top: -12 });
    else if (e.clientY > box.bottom - 32) list.scrollBy({ top: 12 });
    const rows = [...list.children] as HTMLElement[];
    const before = rows.findIndex((row) => {
      const r = row.getBoundingClientRect();
      return e.clientY < r.top + r.height / 2;
    });
    dragOver = before === -1 ? rows.length : before;
  }

  function onpointerup() {
    const from = dragFrom;
    const before = dragOver;
    press = null;
    dragFrom = null;
    dragOver = null;
    if (from === null || before === null) return;
    // The click that ends a drag doesn't also play the song.
    justDragged = true;
    setTimeout(() => (justDragged = false), 0);
    const to = from < before ? before - 1 : before;
    if (to !== from) void player.move(from, to);
  }

  function cancel() {
    press = null;
    dragFrom = null;
    dragOver = null;
  }
</script>

<!-- Followed on the window, so the drag goes on if the queue redraws under the pointer. -->
<svelte:window {onpointermove} {onpointerup} onpointercancel={cancel} onblur={cancel} />

<aside class="side-panel" aria-label={t("Queue")}>
  <header>
    <PanelTabs panel="queue" {onpick} />
    <span class="count grow">{t("{count} up next", { count: upNext })}</span>
    {#if queue.tracks.length > 0}
      <button class="text-button" onclick={() => player.clear()}>{t("Clear")}</button>
    {/if}
    <button class="icon-button" title={t("Close")} onclick={onclose}><Icon name="close" size={18} /></button>
  </header>

  {#if queue.tracks.length === 0}
    <p class="panel-empty">{t("Play an album or song and it shows up here.")}</p>
  {:else}
    <ol class="panel-body" class:sorting={dragFrom !== null} bind:this={list}>
      {#each queue.tracks as track, i (keys[i])}
        <li
          animate:flip={timing("gentle")}
          out:slide={timing("snappy")}
          class:current={i === queue.index}
          class:played={queue.index !== null && i < queue.index}
          class:missing={missing.has(i)}
          class:dragging={dragFrom === i}
          class:drop-before={dragOver === i}
          class:drop-after={dragOver === queue.tracks.length && i === queue.tracks.length - 1}
        >
          <button
            class="row"
            onclick={() => {
              if (!justDragged) void player.jump(i);
            }}
            title={t("Play")}
            onpointerdown={(e) => onpointerdown(e, i)}
          >
            <Cover art={track.art} url={track.art_url} fallback={songFallback(track)} size={36} />
            <span class="meta">
              <span class="title">{track.title}</span>
              <span class="artist">{missing.has(i) ? t("File not found, skipped") : track.artist}</span>
            </span>
            <span class="time">{track.duration_ms ? duration(track.duration_ms) : ""}</span>
          </button>
          <button class="icon-button remove" title={t("Remove from queue")} onclick={() => player.remove(i)}
            ><Icon name="close" size={16} /></button
          >
        </li>
      {/each}
    </ol>
  {/if}
</aside>

<style>
  .count {
    color: var(--text-muted);
    font-size: var(--text-sm);
  }

  ol {
    list-style: none;
    margin: 0;
    padding: 0 var(--space-2) var(--space-4);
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

  /* Only the cover dims, so the reason stays easy to read. */
  li.missing {
    opacity: 1;
  }

  li.missing :global(.cover) {
    opacity: 0.4;
  }

  li.missing .artist {
    color: var(--text-secondary);
  }

  li {
    position: relative;
  }

  li.dragging {
    opacity: 0.4;
  }

  .sorting,
  .sorting button {
    cursor: grabbing;
    user-select: none;
  }

  li.drop-before::before,
  li.drop-after::after {
    content: "";
    position: absolute;
    left: var(--space-2);
    right: var(--space-2);
    height: 2px;
    border-radius: var(--radius-line);
    background: var(--text-primary);
  }

  li.drop-before::before {
    top: -1px;
  }

  li.drop-after::after {
    bottom: -1px;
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

  .remove {
    visibility: hidden;
    margin-right: var(--space-1);
  }

  li:hover .remove,
  .remove:focus-visible {
    visibility: visible;
  }

</style>
