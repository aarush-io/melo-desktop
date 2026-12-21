<script lang="ts">
  import { artUrl } from "../lib/api";
  import Icon from "./Icon.svelte";

  let {
    art,
    url = null,
    size = 48,
    label = "",
    round = false,
    fit = "square",
  }: {
    art: string | null | undefined;
    /** A cover on the web, used when there is none in the cache. */
    url?: string | null;
    size?: number | "fill";
    label?: string;
    round?: boolean;
    /** "natural" keeps the picture's own shape, for a wide video thumbnail; only with "fill". */
    fit?: "square" | "natural";
  } = $props();
  const px = $derived(size === "fill" ? null : `${size}px`);
  const src = $derived(artUrl(art) ?? url);
  let failed = $state(false);
  $effect(() => {
    void src;
    failed = false;
  });
</script>

<div
  class="cover"
  class:fill={size === "fill"}
  class:big={size === "fill" || size >= 96}
  class:natural={size === "fill" && fit === "natural" && src && !failed}
  class:round style:width={px} style:height={px}>
  {#if src && !failed}
    <img
      {src}
      alt={label}
      loading="lazy"
      decoding="async"
      referrerpolicy="no-referrer"
      onerror={() => (failed = true)}
    />
  {:else}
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

  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    /* A style can show covers in black and white until they are pointed at. */
    filter: var(--cover-filter);
    transition: filter var(--duration-normal) var(--ease-standard);
  }
</style>
