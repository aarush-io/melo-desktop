<script lang="ts">
  import { untrack } from "svelte";
  import { artUrl, reportCoverFailure } from "../lib/api";
  import { fallbackKey, findCover, type CoverFallback } from "../lib/cover-fallback";
  import Icon from "./Icon.svelte";

  let {
    art,
    url = null,
    size = 48,
    label = "",
    round = false,
    fit = "square",
    pending = false,
    fallback,
  }: {
    art: string | null | undefined;
    /** A cover on the web, used when there is none in the cache. */
    url?: string | null;
    size?: number | "fill";
    label?: string;
    round?: boolean;
    /** "natural" keeps the picture's own shape, for a wide video thumbnail; only with "fill". */
    fit?: "square" | "natural";
    /** The picture is still being looked up: shimmer instead of the empty-cover icon. */
    pending?: boolean;
    /** Where to find another picture when this one is missing or doesn't load. */
    fallback?: CoverFallback;
  } = $props();
  const px = $derived(size === "fill" ? null : `${size}px`);
  const primary = $derived(artUrl(art) ?? url);
  const backupKey = $derived(fallbackKey(fallback));

  let primaryFailed = $state(false);
  let backup = $state<string | null>(null);
  let backupFailed = $state(false);
  let looking = $state(false);
  let loaded = $state(false);
  let img = $state<HTMLImageElement | null>(null);

  $effect(() => {
    void primary;
    void backupKey;
    primaryFailed = false;
    backup = null;
    backupFailed = false;
  });

  // The address is missing or dead: look for another picture of the same thing.
  const needBackup = $derived(backupKey !== "" && (!primary || primaryFailed));
  $effect(() => {
    if (!needBackup) return;
    const f = untrack(() => fallback);
    if (!f) return;
    let live = true;
    looking = true;
    findCover(f, untrack(() => primary))
      .then((u) => {
        if (live) backup = u;
      })
      .finally(() => {
        if (live) looking = false;
      });
    return () => {
      live = false;
      looking = false;
    };
  });

  const src = $derived(primary && !primaryFailed ? primary : backupFailed ? null : backup);
  $effect(() => {
    void src;
    loaded = false;
  });
  // A picture already in the browser's cache may be complete before the handler is there.
  $effect(() => {
    if (img?.complete && img.naturalWidth > 0) loaded = true;
  });
  const waiting = $derived((!!src && !loaded) || (!src && (pending || looking)));

  function failed() {
    if (!src) return;
    reportCoverFailure(src);
    if (src === primary) primaryFailed = true;
    else backupFailed = true;
  }
</script>

<div
  class="cover"
  class:fill={size === "fill"}
  class:big={size === "fill" || size >= 96}
  class:natural={size === "fill" && fit === "natural" && src}
  class:waiting
  class:round style:width={px} style:height={px}>
  {#if src}
    <img
      bind:this={img}
      class:shown={loaded}
      {src}
      alt={label}
      loading="lazy"
      decoding="async"
      referrerpolicy="no-referrer"
      onload={() => (loaded = true)}
      onerror={failed}
    />
  {:else if !pending && !looking}
    <Icon name={round ? "user" : "note"} size={size === "fill" ? 40 : Math.max(16, size * 0.4)} />
  {/if}
</div>

<style>
  .cover {
    flex: none;
    display: grid;
    place-items: center;
    border-radius: var(--radius-sm);
    background: var(--surface-3);
    color: var(--text-muted);
    overflow: hidden;
    box-sizing: border-box;
    border: var(--cover-border);
  }

  /* The shadow is for covers big enough to carry it. */
  .big {
    box-shadow: var(--cover-shadow);
  }

  .round {
    border-radius: var(--radius-round);
  }

  .fill {
    width: 100%;
    aspect-ratio: 1;
    border-radius: var(--radius-md);
  }

  .fill.round {
    border-radius: var(--radius-round);
  }

  .natural {
    aspect-ratio: auto;
  }

  .natural img {
    height: auto;
    max-height: 42vh;
    object-fit: contain;
  }

  .fill.round {
    border-radius: var(--radius-round);
  }

  /* Still loading: a soft light passing over the empty cover. */
  .waiting {
    background: linear-gradient(
        100deg,
        transparent 30%,
        color-mix(in srgb, var(--text-primary) 7%, transparent) 50%,
        transparent 70%
      )
      var(--surface-3);
    background-size: 250% 100%;
    animation: shimmer 1.4s ease-in-out infinite;
  }

  @keyframes shimmer {
    from {
      background-position: 120% 0;
    }
    to {
      background-position: -120% 0;
    }
  }

  :global(:root[data-motion="off"]) .waiting {
    animation: none;
  }

  @media (prefers-reduced-motion: reduce) {
    .waiting {
      animation: none;
    }
  }

  img {
    opacity: 0;
    transition:
      opacity var(--duration-normal) var(--ease-standard),
      filter var(--duration-normal) var(--ease-standard);
  }

  img.shown {
    opacity: 1;
  }

  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    /* A style can show covers in black and white until they are pointed at. */
    filter: var(--cover-filter);
  }
</style>
