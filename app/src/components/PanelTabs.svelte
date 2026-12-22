<script lang="ts">
  // The tabs at the top of the side panel: Queue and Lyrics share one panel.
  import { t } from "../lib/i18n.svelte";
  import type { Panel } from "../lib/types";

  let { panel, onpick }: { panel: Panel; onpick: (panel: Panel) => void } = $props();

  const tabs: { id: Panel; label: string; key: string }[] = [
    { id: "queue", label: "Queue", key: "Q" },
    { id: "lyrics", label: "Lyrics", key: "L" },
  ];
</script>

<div class="panel-tabs" role="tablist" aria-label={t("Side panel")}>
  {#each tabs as tab (tab.id)}
    <button
      role="tab"
      aria-selected={panel === tab.id}
      class:selected={panel === tab.id}
      title={`${t(tab.label)} (${tab.key})`}
      onclick={() => onpick(tab.id)}>{t(tab.label)}</button
    >
  {/each}
</div>

<style>
  .panel-tabs {
    display: flex;
    gap: 2px;
    padding: 3px;
    border: var(--panel-border);
    border-radius: var(--radius-pill);
    background: var(--surface-2);
  }

  button {
    height: 28px;
    padding: 0 var(--space-3);
    border: none;
    border-radius: var(--radius-pill);
    background: transparent;
    color: var(--text-secondary);
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    cursor: pointer;
  }

  button:hover {
    color: var(--text-primary);
  }

  button.selected {
    background: var(--selected-bg);
    color: var(--on-selected);
  }
</style>
