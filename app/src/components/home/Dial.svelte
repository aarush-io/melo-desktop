<script lang="ts">
  // The dial at the top of Home: Speed Dial, Artists or Mixes as two rows of square tiles.
  // A wider window adds columns rather than growing the tiles.
  import { t } from "../../lib/i18n.svelte";
  import { dialTiles, type DialView } from "../../lib/home.svelte";
  import { menu } from "../../lib/menu.svelte";
  import { pinStore } from "../../lib/pins.svelte";
  import { youtube } from "../../lib/youtube.svelte";
  import type { YouTubeShelf, YouTubeSong } from "../../lib/types";
  import Cover from "../Cover.svelte";
  import Icon from "../Icon.svelte";

  let { shelves, songs, loading }: { shelves: YouTubeShelf[]; songs: YouTubeSong[]; loading: boolean } = $props();

  const TILE = 152;
  const GAP = 16;

  let view = $state<DialView>("speed");
  let deal = $state(0);
  let width = $state(0);

  const views: { id: DialView; label: string }[] = [
    { id: "speed", label: "Speed Dial" },
    { id: "artists", label: "Artists" },
    { id: "mixes", label: "Mixes" },
  ];

  const columns = $derived(Math.max(3, Math.floor((width + GAP) / (TILE + GAP))));
  const all = $derived(dialTiles(view, shelves, pinStore.list, deal));
  const lucky = $derived(view === "speed" && songs.length > 0);
  const tiles = $derived(all.slice(0, columns * 2 - (lucky ? 1 : 0)));
  // While Home is still loading, the empty places hold the shape of the tiles to come.
  const waitingSlots = $derived(loading ? Math.max(0, columns * 2 - tiles.length) : 0);

  function feelLucky() {
    const song = songs[Math.floor(Math.random() * songs.length)];
    if (song) void youtube.radio(song);
  }
</script>

<section class="dial" aria-label={t("Speed Dial")}>
  <header>
    <div class="switch" role="tablist" aria-label={t("Speed Dial")}>
      {#each views as v (v.id)}
        <button role="tab" aria-selected={view === v.id} class:on={view === v.id} onclick={() => (view = v.id)}
          >{t(v.label)}</button
        >
      {/each}
    </div>
    <span class="grow"></span>
    {#if all.length > tiles.length || deal > 0}
      <button class="quiet-button" onclick={() => (deal += 1)}><Icon name="shuffle" size={16} /> {t("Deal again")}</button>
    {/if}
  </header>

  <div class="grid stagger" bind:clientWidth={width} style:grid-template-columns={`repeat(${columns}, minmax(0, 1fr))`}>
    {#if tiles.length === 0 && loading}
      {#each { length: columns * 2 } as _, i (i)}
        <span class="placeholder" aria-hidden="true"></span>
      {/each}
    {:else if tiles.length === 0}
      <p class="empty">
        {view === "artists"
          ? t("Artists you pin or play show up here.")
          : view === "mixes"
            ? t("Your mixes from YouTube Music show up here.")
            : t("Pin albums, artists and playlists to keep them here.")}
      </p>
    {:else}
      {#each tiles as tile (tile.key)}
        <div class="tile" class:round={tile.round} role="group" oncontextmenu={(e) => menu.show(e, tile.menu())}>
          <button class="open" onclick={tile.open} title={tile.subtitle ? `${tile.title} · ${tile.subtitle}` : tile.title} aria-label={tile.title}>
            <Cover
              art={tile.art}
              url={tile.url}
              fallback={tile.fallback}
              size="fill"
              round={tile.round}
              label={tile.title}
            />
            <span class="name">
              <span class="title">{tile.title}</span>
              {#if tile.subtitle}<span class="sub">{tile.subtitle}</span>{/if}
            </span>
          </button>
          {#if tile.pinned}<span class="pin" title={t("Pinned")}><Icon name="pin" size={12} /></span>{/if}
          {#if tile.play}
            <button class="play" title={t("Play {title}", { title: tile.title })} onclick={tile.play}
              ><Icon name="play" size={18} /></button
            >
          {/if}
        </div>
      {/each}
      {#each { length: waitingSlots } as _, i (i)}
        <span class="placeholder" aria-hidden="true"></span>
      {/each}
      {#if lucky}
        <button class="lucky" onclick={feelLucky}>
          <Icon name="radio" size={28} />
          <span>{t("I'm feeling lucky")}</span>
        </button>
      {/if}
    {/if}
  </div>
</section>

<style>
  .dial {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  header {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .grow {
    flex: 1;
  }

  .switch {
    display: flex;
    gap: 2px;
    padding: 3px;
    border-radius: var(--radius-pill);
    background: var(--surface-2);
  }

  .switch button {
    padding: 6px var(--space-4);
    border: none;
    border-radius: var(--radius-pill);
    background: transparent;
    color: var(--text-secondary);
    font-weight: var(--weight-medium);
    cursor: pointer;
  }

  .switch button:hover {
    color: var(--text-primary);
  }

  .switch button.on {
    background: var(--selected-bg);
    color: var(--on-selected);
  }

  .quiet-button {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    padding: 6px var(--space-3);
    border: none;
    border-radius: var(--radius-pill);
    background: transparent;
    color: var(--text-secondary);
    font-weight: var(--weight-medium);
    cursor: pointer;
  }

  .quiet-button:hover {
    background: var(--surface-2);
    color: var(--text-primary);
  }

  .grid {
    display: grid;
    gap: 16px;
  }

  .tile {
    position: relative;
    min-width: 0;
  }

  .open {
    position: relative;
    display: block;
    width: 100%;
    padding: 0;
    border: none;
    border-radius: var(--radius-card);
    background: transparent;
    color: inherit;
    text-align: left;
    cursor: pointer;
    overflow: hidden;
  }

  .round .open {
    border-radius: var(--radius-round);
  }

  .open :global(.cover) {
    border-radius: var(--radius-card);
    transition: transform var(--duration-fast) var(--ease-standard);
  }

  .round .open :global(.cover) {
    border-radius: var(--radius-round);
  }

  .tile:hover .open :global(.cover) {
    transform: scale(1.03);
  }

  /* The name shows over the cover on hover or focus, as in Melo for Android. */
  .name {
    position: absolute;
    inset: auto 0 0 0;
    display: flex;
    flex-direction: column;
    padding: var(--space-6) var(--space-3) var(--space-3);
    background: var(--art-fade);
    color: var(--on-art);
    opacity: 0;
    transition: opacity var(--duration-fast) var(--ease-standard);
  }

  .tile:not(.round) .name {
    padding-right: 52px;
  }

  .round .name {
    inset: auto 0 0 0;
    align-items: center;
    text-align: center;
    padding-bottom: var(--space-5);
  }

  .tile:hover .name,
  .open:focus-visible .name {
    opacity: 1;
  }

  .title,
  .sub {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 100%;
  }

  .title {
    font-weight: var(--weight-bold);
  }

  .sub {
    font-size: var(--text-sm);
    opacity: 0.85;
  }

  .pin {
    position: absolute;
    top: 8px;
    left: 8px;
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: var(--radius-round);
    background: var(--brand-light);
    color: var(--on-brand);
    pointer-events: none;
  }

  .round .pin {
    top: 4px;
    left: 4px;
  }

  .play {
    position: absolute;
    right: 8px;
    bottom: 8px;
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    padding: 0;
    border: none;
    border-radius: var(--radius-round);
    background: var(--art-button-bg);
    color: var(--art-button-fg);
    box-shadow: var(--shadow-1);
    cursor: pointer;
    opacity: 0;
    transform: translateY(4px);
    transition:
      opacity var(--duration-fast) var(--ease-standard),
      transform var(--duration-fast) var(--ease-standard);
  }

  .round .play {
    right: 4px;
    bottom: 4px;
  }

  .tile:hover .play,
  .play:focus-visible {
    opacity: 1;
    transform: none;
  }

  .lucky {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--space-2);
    aspect-ratio: 1;
    padding: var(--space-3);
    border: var(--border-width) dashed var(--border);
    border-radius: var(--radius-card);
    background: var(--surface-1);
    color: var(--text-secondary);
    font-weight: var(--weight-medium);
    cursor: pointer;
  }

  .lucky:hover {
    background: var(--surface-2);
    color: var(--text-primary);
  }

  /* A tile still to come: its shape, with a soft light passing over it. */
  .placeholder {
    aspect-ratio: 1;
    border-radius: var(--radius-card);
    background: linear-gradient(
        100deg,
        transparent 30%,
        color-mix(in srgb, var(--text-primary) 7%, transparent) 50%,
        transparent 70%
      )
      var(--surface-2);
    background-size: 250% 100%;
    animation: shimmer 1.4s ease-in-out infinite;
  }

  .placeholder:nth-child(2n) {
    animation-delay: 0.12s;
  }

  .placeholder:nth-child(3n) {
    animation-delay: 0.24s;
  }

  :global(:root[data-motion="off"]) .placeholder {
    animation: none;
  }

  .empty {
    grid-column: 1 / -1;
    margin: 0;
    padding: var(--space-5);
    border: var(--border-width) dashed var(--border);
    border-radius: var(--radius-card);
    color: var(--text-muted);
    text-align: center;
  }

  @keyframes shimmer {
    from {
      background-position: 120% 0;
    }
    to {
      background-position: -120% 0;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .placeholder {
      animation: none;
    }
  }
</style>
