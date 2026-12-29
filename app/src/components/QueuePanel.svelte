<script lang="ts">
  import { playlists } from "../lib/playlists.svelte";
  import { t } from "../lib/i18n.svelte";
  import { player } from "../lib/api";
  import { duration } from "../lib/format";
  import { playerStore } from "../lib/player.svelte";
  import Cover from "./Cover.svelte";
  import { songFallback } from "../lib/cover-fallback";
  import Icon from "./Icon.svelte";
  import PanelTabs from "./PanelTabs.svelte";
  import type { Panel, Track } from "../lib/types";
  import { likeable, likes } from "../lib/likes.svelte";
  import { isMenuKey, menu, type MenuEntry } from "../lib/menu.svelte";
  import { flip } from "svelte/animate";
  import { slide } from "svelte/transition";
  import { timing } from "../lib/motion";
  import { RowWindow } from "../lib/rows.svelte";

  let {
    similarOn,
    onsimilar,
    onclose,
    onpick,
  }: {
    similarOn: boolean;
    onsimilar: (on: boolean) => void;
    onclose: () => void;
    onpick: (panel: Panel) => void;
  } = $props();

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
  /** The rows drawn of the listener's own songs, which can be thousands. */
  const own = new RowWindow(() => queue.own);
  const upNext = $derived(queue.index === null ? 0 : queue.own - queue.index - 1);

  // Under the heading: what the similar songs are like, or why there are none.
  const similar = $derived(playerStore.similar);
  const lastPlays = $derived(upNext <= 0);
  const note = $derived.by(() => {
    switch (similar.status) {
      case "off":
        return lastPlays ? t("Melo stops after this song.") : t("Melo stops after your last song.");
      case "room":
        return t("Similar songs are off in rooms.");
      case "offline":
        return lastPlays
          ? t("You're in Offline mode, so Melo stops after this song.")
          : t("You're in Offline mode, so Melo stops after your last song.");
      case "repeat":
        return t("Repeat is on, so your queue has no end.");
      case "sleep":
        return t("The sleep timer stops after this song.");
      case "file":
        return t("Melo can't find songs like a file on this computer.");
      case "looking":
        return t("Looking for similar songs…");
      case "failed":
        return t("Couldn't reach YouTube Music. Melo will try again.");
      case "nothing":
        return t("No similar songs found.");
      case "ready":
        return similar.like ? t("Like {title}", { title: similar.like }) : "";
      default:
        return similar.like ? t("Songs like {title} play after yours.", { title: similar.like }) : "";
    }
  });

  function entries(i: number): MenuEntry[] {
    const track = queue.tracks[i];
    return [
      ...(i >= queue.own ? [{ label: t("Keep in queue"), icon: "plus" as const, run: () => void player.keep(i) }] : []),
      { label: t("Remove from queue"), icon: "close" as const, run: () => void player.remove(i) },
      ...(track ? [likes.entry(likeable(track)), playlists.entry(likeable(track))] : []),
    ];
  }

  // Dragging is done with pointer events rather than the web's drag and drop, which the
  // Windows webview doesn't always deliver inside the queue.
  let dragFrom = $state<number | null>(null);
  let dragOver = $state<number | null>(null);
  let press: { index: number; y: number } | null = null;
  let justDragged = false;
  /** A similar song is held over the listener's own, at their end. */
  let keeping = $state(false);
  let list: HTMLElement | undefined = $state();
  let heading: HTMLElement | undefined = $state();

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
    const rows = [...list.querySelectorAll<HTMLElement>("li")];
    const before = rows.findIndex((row) => {
      const r = row.getBoundingClientRect();
      return e.clientY < r.top + r.height / 2;
    });
    // Rows out of view aren't drawn, so a row's place is the one it carries.
    const over = before === -1 ? Number(rows.at(-1)?.dataset.i ?? -1) + 1 : Number(rows[before]!.dataset.i);
    // The listener's own songs stay above the heading. A similar one can cross it.
    const head = heading?.getBoundingClientRect();
    keeping = dragFrom >= queue.own && over === queue.own && !!head && e.clientY < head.top + head.height / 2;
    dragOver = dragFrom < queue.own ? Math.min(over, queue.own) : over;
  }

  function onpointerup() {
    const from = dragFrom;
    const before = dragOver;
    const keep = keeping;
    cancel();
    if (from === null || before === null) return;
    // The click that ends a drag doesn't also play the song.
    justDragged = true;
    setTimeout(() => (justDragged = false), 0);
    if (keep) {
      void player.keep(from);
      return;
    }
    const to = from < before ? before - 1 : before;
    if (to !== from) void player.move(from, to);
  }

  function cancel() {
    press = null;
    dragFrom = null;
    dragOver = null;
    keeping = false;
  }

  /** The line under the last row of a part, where a song dropped there goes. */
  function dropAfter(i: number): boolean {
    if (dragFrom === null || dragOver !== i + 1) return false;
    if (i === queue.own - 1) return dragFrom < queue.own || keeping;
    return i === queue.tracks.length - 1;
  }

  function dropBefore(i: number): boolean {
    return dragOver === i && !(i === queue.own && (keeping || (dragFrom ?? 0) < queue.own));
  }
</script>

{#snippet rows(tracks: Track[], from: number)}
  {@const first = from === 0 ? own.start : 0}
  {#each from === 0 ? tracks.slice(own.start, own.end) : tracks as track, n (keys[from + first + n])}
    {@const i = from + first + n}
    {@const added = i >= queue.own}
    <li
      data-i={i}
      aria-posinset={i - from + 1}
      aria-setsize={tracks.length}
      animate:flip={own.big ? { duration: 0 } : timing("gentle")}
      out:slide={own.big ? { duration: 0 } : timing("snappy")}
      class:current={i === queue.index}
      class:played={queue.index !== null && i < queue.index}
      class:missing={missing.has(i)}
      class:dragging={dragFrom === i}
      class:drop-before={dropBefore(i)}
      class:drop-after={dropAfter(i)}
      oncontextmenu={(e) => menu.show(e, entries(i))}
    >
      <button
        class="row"
        onclick={() => {
          if (!justDragged) void player.jump(i);
        }}
        title={t("Play")}
        onpointerdown={(e) => onpointerdown(e, i)}
        onkeydown={(e) => {
          if (isMenuKey(e)) menu.show(e, entries(i));
        }}
      >
        <Cover art={track.art} url={track.art_url} fallback={songFallback(track)} size={36} />
        <span class="meta">
          <span class="title">{track.title}</span>
          <span class="artist">{missing.has(i) ? t("File not found, skipped") : track.artist}</span>
        </span>
        <span class="time">{track.duration_ms ? duration(track.duration_ms) : ""}</span>
      </button>
      {#if added}
        <button
          class="icon-button act"
          title={t("Keep in queue")}
          aria-label={t("Keep {title} in queue", { title: track.title })}
          onclick={() => player.keep(i)}><Icon name="plus" size={16} /></button
        >
      {/if}
      <button class="icon-button act" title={t("Remove from queue")} onclick={() => player.remove(i)}
        ><Icon name="close" size={16} /></button
      >
    </li>
  {/each}
{/snippet}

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
    <div class="panel-body" class:sorting={dragFrom !== null} bind:this={list}>
      <ol
        aria-label={t("Your queue")}
        tabindex="-1"
        use:own.attach
        style:padding-top={own.before}
        style:padding-bottom={own.after}
      >
        {@render rows(queue.tracks.slice(0, queue.own), 0)}
      </ol>
      <div class="similar" bind:this={heading}>
        <label>
          <span>{t("Similar songs")}</span>
          <input
            type="checkbox"
            role="switch"
            checked={similarOn}
            onchange={(e) => onsimilar(e.currentTarget.checked)}
          />
        </label>
        <p role="status">{note}</p>
      </div>
      {#if queue.tracks.length > queue.own}
        <ol aria-label={t("Similar songs")}>
          {@render rows(queue.tracks.slice(queue.own), queue.own)}
        </ol>
      {/if}
    </div>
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
    padding: 0 var(--space-2);
  }

  .panel-body {
    padding-bottom: var(--space-4);
  }

  .similar {
    padding: var(--space-4) var(--space-4) var(--space-2);
  }

  .similar label {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    font-weight: 600;
    cursor: pointer;
  }

  .similar p {
    margin: var(--space-1) 0 0;
    color: var(--text-secondary);
    font-size: var(--text-sm);
    overflow-wrap: anywhere;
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

  /* Only the cover dims, so the words stay easy to read. */
  li.played :global(.cover) {
    opacity: 0.55;
  }

  li.missing :global(.cover) {
    opacity: 0.4;
  }

  li.current .artist,
  li.current .time {
    color: var(--text-secondary);
  }

  /* A song without an artist takes as much room, as long queues count on equal rows. */
  .title:empty::before,
  .artist:empty::before {
    content: "\200b";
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

  .act {
    visibility: hidden;
    margin-right: var(--space-1);
  }

  li:hover .act,
  li:focus-within .act {
    visibility: visible;
  }

</style>
