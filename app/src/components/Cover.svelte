<script lang="ts">
  import { artUrl } from "../lib/api";
  import Icon from "./Icon.svelte";

  let {
    art,
    size = 48,
    label = "",
  }: { art: string | null | undefined; size?: number | "fill"; label?: string } = $props();
  const px = $derived(size === "fill" ? null : `${size}px`);
  const src = $derived(artUrl(art));
  let failed = $state(false);
  $effect(() => {
    void src;
    failed = false;
  });
</script>

<div class="cover" class:fill={size === "fill"} style:width={px} style:height={px}>
  {#if src && !failed}
    <img {src} alt={label} loading="lazy" decoding="async" onerror={() => (failed = true)} />
  {:else}
    <Icon name="note" size={size === "fill" ? 40 : Math.max(16, size * 0.4)} />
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
  }

  .fill {
    width: 100%;
    aspect-ratio: 1;
    border-radius: var(--radius-md);
  }

  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
</style>
