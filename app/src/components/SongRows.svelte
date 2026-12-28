<script lang="ts" generics="T extends object">
  // The rows of a list of songs. A long one draws only those in view, and says how many there
  // are in all. With a list that loads in parts, coming near its end loads the next one.
  import type { Snippet } from "svelte";
  import { t } from "../lib/i18n.svelte";
  import { RowWindow } from "../lib/rows.svelte";
  import type { SongList } from "../lib/song-list.svelte";

  let {
    items,
    list = null,
    row,
  }: {
    items: T[];
    list?: Pick<SongList<T>, "done" | "error" | "items" | "load" | "loading" | "query" | "total"> | null;
    row: Snippet<[T, number]>;
  } = $props();

  const rows = new RowWindow(() => items.length);
  const total = $derived(list && !list.done && !list.query.trim() ? Math.max(list.total, items.length) : items.length);
  const drawn = $derived(items.slice(rows.start, rows.end));

  let end: HTMLElement | undefined = $state();
  $effect(() => {
    if (!list || list.done || list.error || !end) return;
    // Again after each part: the end may still be in view.
    void list.items.length;
    const seen = new IntersectionObserver((e) => e.some((x) => x.isIntersecting) && void list?.load(), {
      rootMargin: "800px",
    });
    seen.observe(end);
    return () => seen.disconnect();
  });
</script>

<div
  class="rows"
  role="list"
  tabindex="-1"
  use:rows.attach
  style:padding-top={rows.before}
  style:padding-bottom={rows.after}
>
  {#each drawn as item, n (rows.start + n)}
    {@const i = rows.start + n}
    <div role="listitem" aria-posinset={i + 1} aria-setsize={total} data-i={i}>
      {@render row(item, i)}
    </div>
  {/each}
</div>
{#if list && !list.done}
  <div class="end" bind:this={end}>
    {#if list.loading}<span class="spinner" aria-label={t("Loading")}></span>{/if}
  </div>
{/if}

<style>
  .rows {
    outline: none;
    /* The padding stands in for rows; the browser must not scroll to make up for it. */
    overflow-anchor: none;
  }

  .end {
    display: grid;
    place-items: center;
    min-height: 48px;
  }
</style>
