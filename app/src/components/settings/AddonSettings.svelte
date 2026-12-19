<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  // The listener's add-ons: add one by its address, turn each on or off, pick its quality,
  // and set the order they're asked in.
  import Icon from "../Icon.svelte";
  import {
    addonAdd,
    addonMove,
    addonRemove,
    addonSetEnabled,
    addonSetQuality,
  } from "../../lib/api";
  import { addons } from "../../lib/addons.svelte";

  let url = $state("");
  let adding = $state(false);
  let error = $state<string | null>(null);

  async function add(e: SubmitEvent) {
    e.preventDefault();
    if (!url.trim()) return;
    adding = true;
    error = null;
    try {
      await addonAdd(url.trim());
      url = "";
      await addons.refresh();
    } catch (err) {
      error = String(err);
    } finally {
      adding = false;
    }
  }

  function act(work: Promise<void>) {
    work.then(() => addons.refresh()).catch((e) => (error = String(e)));
  }
</script>

<div class="card-group">
  {#each addons.list as addon, i (addon.id)}
    <div class="card-row">
      <span>
        {addon.name}
        <small>
          {addon.host}{addon.version ? ` · ${addon.version}` : ""}{addon.allow_downloads
            ? ""
            : " · playback only"}
        </small>
      </span>
      <span class="controls">
        {#if addon.quality_options.length > 0}
          <select
            aria-label={t("Quality from {name}", { name: addon.name })}
            value={addon.picked_quality ?? addon.quality_options[0]!.value}
            onchange={(e) => act(addonSetQuality(addon.id, e.currentTarget.value))}
          >
            {#each addon.quality_options as q (q.value)}
              <option value={q.value}>{q.label}</option>
            {/each}
          </select>
        {/if}
        <button
          class="icon-button"
          title={t("Ask it sooner")}
          disabled={i === 0}
          onclick={() => act(addonMove(addon.id, -1))}><Icon name="back" size={16} /></button
        >
        <button
          class="icon-button"
          title={t("Ask it later")}
          disabled={i === addons.list.length - 1}
          onclick={() => act(addonMove(addon.id, 1))}><Icon name="forward" size={16} /></button
        >
        <button class="icon-button" title={t("Remove")} onclick={() => act(addonRemove(addon.id))}
          ><Icon name="trash" size={16} /></button
        >
        <input
          type="checkbox"
          role="switch"
          aria-label={t("Use {name}", { name: addon.name })}
          checked={addon.enabled}
          onchange={(e) => act(addonSetEnabled(addon.id, e.currentTarget.checked))}
        />
      </span>
    </div>
  {/each}
  <form class="card-row" onsubmit={add}>
    <span>
      {t("Add an add-on")}
      <small>{t("Paste its https:// address. Melo asks it what it is before adding it")}</small>
    </span>
    <span class="controls">
      <input type="url" placeholder={t("https://")} bind:value={url} disabled={adding} />
      <button class="secondary" disabled={adding || !url.trim()}
        >{#if adding}<span class="spinner"></span>{:else}{t("Add")}{/if}</button
      >
    </span>
  </form>
</div>
{#if error}<p class="error-box below" role="alert">{error}</p>{/if}

<style>
  .controls {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .icon-button {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border: none;
    border-radius: var(--radius-pill);
    background: transparent;
    color: var(--text-secondary);
    cursor: pointer;
  }

  .icon-button:disabled {
    opacity: 0.35;
    cursor: default;
  }

  .icon-button:not(:disabled):hover {
    background: var(--surface-3);
    color: var(--text-primary);
  }

  .icon-button :global(svg) {
    transform: rotate(90deg);
  }

  .icon-button[title="Remove"] :global(svg) {
    transform: none;
  }

  input[type="url"] {
    width: 240px;
  }

  .below {
    margin-top: var(--space-2);
  }
</style>
