<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import PageView from "./PageView.svelte";
  import { youtubeBrowse } from "../../lib/api";
  import { youtube } from "../../lib/youtube.svelte";
  import type { YouTubeBrowse, YouTubePage } from "../../lib/types";

  /** Loads a YouTube Music page and shows it. Chips swap the page in place. */
  let { browse }: { browse: YouTubeBrowse } = $props();

  let shown = $state<YouTubeBrowse | null>(null);
  let page = $state<YouTubePage | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let ticket = 0;

  async function load(target: YouTubeBrowse) {
    const mine = ++ticket;
    shown = target;
    loading = true;
    error = null;
    try {
      const next = await youtubeBrowse(target);
      if (mine === ticket) page = next;
    } catch (e) {
      if (mine === ticket) error = t("Could not load this page: {error}", { error: String(e) });
    } finally {
      if (mine === ticket) loading = false;
    }
  }

  $effect(() => {
    // Load again when the page asked for changes, or the account does.
    void youtube.accountChanges;
    page = null;
    void load(browse);
  });

  const selectedChip = $derived(
    shown && shown.params && shown.browse_id === browse.browse_id
      ? `${shown.browse_id}:${shown.params}`
      : null,
  );

  function onchip(chip: YouTubeBrowse) {
    const key = `${chip.browse_id}:${chip.params ?? ""}`;
    // Picking the chosen chip again goes back to the whole page.
    void load(key === selectedChip ? browse : chip);
  }
</script>

{#if error}
  <p class="error-box" role="alert">
    {error}
    <button class="secondary" onclick={() => shown && load(shown)}>{t("Try again")}</button>
  </p>
{/if}
{#if page}
  <div class:dim={loading}>
    <PageView {page} {selectedChip} {onchip} />
  </div>
{:else if loading}
  <div class="loading"><span class="spinner" aria-label={t("Loading")}></span></div>
{/if}

<style>
  .dim {
    opacity: 0.6;
    transition: opacity var(--duration-fast) var(--ease-standard);
  }

  .loading {
    display: grid;
    place-items: center;
    padding: var(--space-7) 0;
  }

  .error-box button {
    margin-left: auto;
  }
</style>
