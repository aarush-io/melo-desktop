<script lang="ts">
  // A titled row that scrolls sideways: arrows at the right of its heading page through it,
  // as do Shift with the wheel and a touchpad's sideways swipe.
  import type { Snippet } from "svelte";
  import { t } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";

  let {
    title = null,
    strapline = null,
    badge = null,
    onall,
    actions,
    rows = 1,
    column = "168px",
    children,
  }: {
    title?: string | null;
    strapline?: string | null;
    /** Where the row comes from, such as "YouTube Music", in a small pill by the title. */
    badge?: string | null;
    /** Opens everything in the row; shows "Show all" when given. */
    onall?: () => void;
    /** Buttons beside the arrows, such as Play all. */
    actions?: Snippet;
    /** Rows of items, filled down then across. */
    rows?: number;
    /** The width of one column. */
    column?: string;
    children: Snippet;
  } = $props();

  let track: HTMLElement | undefined = $state();
  let atStart = $state(true);
  let atEnd = $state(true);

  function measure() {
    if (!track) return;
    atStart = track.scrollLeft <= 2;
    atEnd = track.scrollLeft + track.clientWidth >= track.scrollWidth - 2;
  }

  $effect(() => {
    if (!track) return;
    const watch = new ResizeObserver(measure);
    watch.observe(track);
    measure();
    return () => watch.disconnect();
  });

  function page(direction: 1 | -1) {
    if (!track) return;
    track.scrollBy({ left: direction * track.clientWidth * 0.9, behavior: "smooth" });
  }
</script>

<section class="carousel">
  {#if title || onall || actions}
    <header>
      <div class="titles">
        {#if strapline}<span class="strapline">{strapline}</span>{/if}
        <div class="title-line">
          {#if title}<h2>{title}</h2>{/if}
          {#if badge}<span class="badge">{badge}</span>{/if}
        </div>
      </div>
      {@render actions?.()}
      {#if onall}
        <button class="text-link" onclick={onall}>{t("Show all")}</button>
      {/if}
      {#if !(atStart && atEnd)}
        <button class="arrow" aria-label={t("Back")} disabled={atStart} onclick={() => page(-1)}
          ><Icon name="back" size={16} /></button
        >
        <button class="arrow" aria-label={t("Forward")} disabled={atEnd} onclick={() => page(1)}
          ><Icon name="forward" size={16} /></button
        >
      {/if}
    </header>
  {/if}
  <div
    class="track stagger"
    bind:this={track}
    onscroll={measure}
    style:grid-template-rows={`repeat(${rows}, auto)`}
    style:grid-auto-columns={column}
  >
    {@render children()}
  </div>
</section>

<style>
  .carousel {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    min-width: 0;
  }

  header {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .titles {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .title-line {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    min-width: 0;
  }

  .strapline {
    color: var(--text-muted);
    font-size: var(--text-sm);
    text-transform: var(--label-case);
    font-family: var(--font-label);
    letter-spacing: var(--label-tracking);
  }

  h2 {
    margin: 0;
    font-size: var(--text-xl);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .badge {
    flex: none;
    padding: 2px var(--space-2);
    border: var(--border-width) solid var(--border);
    border-radius: var(--radius-pill);
    color: var(--text-secondary);
    font-size: var(--text-xs);
  }

  .text-link {
    padding: var(--space-1) var(--space-2);
    border: none;
    background: transparent;
    color: var(--text-secondary);
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    cursor: pointer;
  }

  .text-link:hover {
    color: var(--text-primary);
    text-decoration: underline;
  }

  .arrow {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    padding: 0;
    border: var(--border-width) solid var(--border);
    border-radius: var(--radius-round);
    background: transparent;
    color: var(--text-primary);
    cursor: pointer;
  }

  .arrow:hover:not(:disabled) {
    background: var(--surface-2);
  }

  .arrow:disabled {
    opacity: 0.35;
    cursor: default;
  }

  .track {
    display: grid;
    grid-auto-flow: column;
    gap: var(--space-2) var(--space-3);
    overflow-x: auto;
    scroll-snap-type: x proximity;
    scrollbar-width: none;
  }

  .track > :global(*) {
    scroll-snap-align: start;
  }
</style>
