<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { player } from "../lib/api";
  import { duration } from "../lib/format";
  import { playerStore } from "../lib/player.svelte";
  import Cover from "./Cover.svelte";
  import Icon from "./Icon.svelte";
  import PanelTabs from "./PanelTabs.svelte";
  import type { Panel } from "../lib/types";

  let { onclose, onpick }: { onclose: () => void; onpick: (panel: Panel) => void } = $props();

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
    <ol class="panel-body">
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
          <button class="row" onclick={() => player.jump(i)} title={t("Play")}>
            <Cover art={track.art} url={track.art_url} size={36} />
            <span class="meta">
              <span class="title">{track.title}</span>
              <span class="artist">{track.artist}</span>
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

  .remove {
    visibility: hidden;
    margin-right: var(--space-1);
  }

  li:hover .remove,
  .remove:focus-visible {
    visibility: visible;
  }

</style>
