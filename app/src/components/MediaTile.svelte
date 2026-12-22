<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import Cover from "./Cover.svelte";
  import Icon from "./Icon.svelte";
  import type { CoverFallback } from "../lib/cover-fallback";
  import { menu as contextMenu, type MenuEntry } from "../lib/menu.svelte";

  /**
   * An album, playlist, artist or song as a square tile, the same for every source: local
   * files, YouTube Music and Spotify.
   */
  let {
    title,
    subtitle = null,
    art = null,
    url = null,
    fallback,
    round = false,
    explicit = false,
    onopen,
    onplay,
    menu,
  }: {
    title: string;
    subtitle?: string | null;
    /** A cover in Melo's art cache. */
    art?: string | null;
    /** A cover on the web. */
    url?: string | null;
    /** Where to find a picture when the cover is missing or dead. */
    fallback?: CoverFallback;
    round?: boolean;
    explicit?: boolean;
    onopen: () => void;
    /** Plays it without opening it; no play button without it. */
    onplay?: () => void;
    /** Entries for its right-click menu; none without it. */
    menu?: () => MenuEntry[];
  } = $props();
</script>

<div class="tile" role="group" oncontextmenu={menu ? (e) => contextMenu.show(e, menu()) : undefined}>
  <button class="open" onclick={onopen} {title}>
    <Cover {art} {url} {fallback} size="fill" {round} label={title} />
    <span class="title">
      {title}
      {#if explicit}<span class="explicit" title={t("Explicit")}>{t("E")}</span>{/if}
    </span>
    {#if subtitle}<span class="sub">{subtitle}</span>{/if}
  </button>
  {#if onplay && !round}
    <button class="play" title={t("Play {title}", { title })} onclick={onplay}><Icon name="play" size={20} /></button>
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

  .open :global(.cover) {
    margin-bottom: var(--space-1);
    transition: transform var(--spring-bouncy-ms) var(--spring-bouncy);
  }

  /* The cover lifts a little under the pointer and sinks back when pressed. */
  .open:hover :global(.cover) {
    transform: translateY(-3px);
  }

  .open:active :global(.cover) {
    transform: translateY(0) scale(0.98);
    transition-duration: var(--duration-fast);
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
    border-radius: var(--radius-bar);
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
    border-radius: var(--radius-round);
    background: var(--selected-bg);
    color: var(--on-selected);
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
