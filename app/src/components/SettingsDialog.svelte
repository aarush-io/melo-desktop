<script lang="ts">
  // Settings as a pop-out: a dialog over the current screen with the groups listed down the
  // left and the picked group on the right. Escape, the close button, or a click outside
  // closes it, and focus goes back to where it was.
  import { onDestroy } from "svelte";
  import { eyedropperBusy } from "../lib/eyedropper";
  import { t } from "../lib/i18n.svelte";
  import { settingsDialog, type SettingsGroup } from "../lib/settings-dialog.svelte";
  import { searchSettings, type SettingEntry } from "../lib/settings-index";
  import type { Settings } from "../lib/types";
  import SettingsScreen from "../screens/Settings.svelte";
  import Icon from "./Icon.svelte";

  let {
    settings,
    onchange,
    onexportlogs,
  }: {
    settings: Settings;
    onchange: (next: Settings) => void;
    onexportlogs: () => void;
  } = $props();

  const groups: { id: SettingsGroup; label: string; icon: "sliders" | "palette" | "play" | "link" | "command" | "download" | "note" }[] = [
    { id: "appearance", label: "Appearance", icon: "sliders" },
    { id: "themes", label: "Themes", icon: "palette" },
    { id: "playback", label: "Playback and sound", icon: "play" },
    { id: "accounts", label: "Accounts and add-ons", icon: "link" },
    { id: "shortcuts", label: "Keyboard shortcuts", icon: "command" },
    { id: "storage", label: "Backup and updates", icon: "download" },
    { id: "about", label: "About", icon: "note" },
  ];

  let panel: HTMLElement | undefined = $state();
  let before: HTMLElement | null = null;
  const open = $derived(settingsDialog.open);
  const current = $derived(groups.find((g) => g.id === settingsDialog.group) ?? groups[0]!);

  $effect(() => {
    if (open) {
      before = document.activeElement as HTMLElement | null;
      queueMicrotask(() => panel?.focus());
    }
  });

  // Searching Settings: results replace the group on the right until one is picked.
  let searchBox: HTMLInputElement | undefined = $state();
  let picked = $state(0);
  const results = $derived(searchSettings(settingsDialog.query, (l) => t(l)));
  const searching = $derived(settingsDialog.query.trim() !== "");
  $effect(() => {
    void settingsDialog.query;
    picked = 0;
  });
  const groupLabel = (id: SettingsGroup) => t(groups.find((g) => g.id === id)?.label ?? "");

  function go(entry: SettingEntry | undefined) {
    if (entry) settingsDialog.reveal(entry.group, entry.label);
  }

  function searchKey(e: KeyboardEvent) {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const n = results.length;
      if (n) picked = (picked + (e.key === "ArrowDown" ? 1 : n - 1)) % n;
    } else if (e.key === "Enter") {
      e.preventDefault();
      go(results[picked]);
    } else if (e.key === "Escape" && settingsDialog.query) {
      e.preventDefault();
      e.stopPropagation();
      settingsDialog.query = "";
    }
  }

  function close() {
    settingsDialog.close();
    before?.focus?.();
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented) return;
    // Ctrl+F inside Settings searches Settings.
    if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === "f") {
      e.preventDefault();
      e.stopPropagation();
      searchBox?.focus();
      searchBox?.select();
      return;
    }
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      close();
    } else if (e.key === "Tab" && panel) {
      // Keep Tab inside the dialog.
      const items = [...panel.querySelectorAll<HTMLElement>("button, [href], input, select, textarea, [tabindex]:not([tabindex='-1'])")].filter(
        (el) => !el.hasAttribute("disabled") && el.offsetParent !== null,
      );
      const first = items[0];
      const last = items[items.length - 1];
      if (!first || !last) return;
      if (e.shiftKey && document.activeElement === first) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && document.activeElement === last) {
        e.preventDefault();
        first.focus();
      }
    }
  }

  function navKey(e: KeyboardEvent, i: number) {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    e.preventDefault();
    const next = groups[(i + (e.key === "ArrowDown" ? 1 : groups.length - 1)) % groups.length]!;
    settingsDialog.group = next.id;
    panel?.querySelector<HTMLElement>(`[data-group="${next.id}"]`)?.focus();
  }

  onDestroy(() => settingsDialog.close());
</script>

{#if open}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="scrim" onpointerdown={(e) => e.target === e.currentTarget && !eyedropperBusy() && close()}>
    <div
      class="dialog"
      role="dialog"
      aria-modal="true"
      aria-label={t("Settings")}
      tabindex="-1"
      bind:this={panel}
      {onkeydown}
    >
      <header>
        <span class="gear"><Icon name="settings" size={20} /></span>
        <h2>{t("Settings")}</h2>
        <button class="close" title={t("Close")} onclick={close}><Icon name="close" size={20} /></button>
      </header>
      <div class="body">
        <nav aria-label={t("Settings")}>
          <label class="find">
            <Icon name="search" size={16} />
            <input
              bind:this={searchBox}
              bind:value={settingsDialog.query}
              type="search"
              placeholder={t("Search settings")}
              aria-label={t("Search settings")}
              aria-controls="settings-results"
              onkeydown={searchKey}
            />
          </label>
          {#each groups as g, i (g.id)}
            <button
              data-group={g.id}
              class:selected={g.id === settingsDialog.group}
              aria-current={g.id === settingsDialog.group ? "page" : undefined}
              onclick={() => (settingsDialog.group = g.id)}
              onkeydown={(e) => navKey(e, i)}
            >
              <span class="chip"><Icon name={g.icon} size={18} /></span>
              <span class="name">{t(g.label)}</span>
            </button>
          {/each}
        </nav>
        <div class="page">
          {#if searching}
            <h1>{t("Search settings")}</h1>
            {#if results.length}
              <ul id="settings-results" class="results" role="listbox" aria-label={t("Search settings")}>
                {#each results as r, i (r.group + r.label)}
                  <li role="option" aria-selected={i === picked}>
                    <button class:picked={i === picked} onclick={() => go(r)} onpointerenter={() => (picked = i)}>
                      <span class="what">{t(r.label)}</span>
                      <span class="where">{groupLabel(r.group)}</span>
                    </button>
                  </li>
                {/each}
              </ul>
            {:else}
              <p class="none">{t("No setting matches “{query}”.", { query: settingsDialog.query.trim() })}</p>
            {/if}
          {/if}
          <div hidden={searching}>
            <h1>{t(current.label)}</h1>
            <SettingsScreen {settings} {onchange} {onexportlogs} group={settingsDialog.group} />
          </div>
        </div>
      </div>
    </div>
  </div>
{/if}

<style>
  .find {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    margin: 0 0 var(--space-3);
    padding: 0 var(--space-3);
    height: 36px;
    border-radius: var(--radius-pill);
    border: var(--border-width) solid var(--search-border);
    background: var(--surface-2);
    color: var(--text-muted);
  }

  .find:focus-within {
    outline: calc(var(--border-width) * 2) solid var(--focus-ring);
  }

  /* The box around it is the field; the input inside draws nothing of its own, whatever the
     shared text-field look does on hover and focus. */
  .find input,
  .find input:hover,
  .find input:focus-visible {
    flex: 1;
    min-width: 0;
    padding: 0;
    border: none;
    background: transparent;
    backdrop-filter: none;
    box-shadow: none;
    color: var(--text-primary);
    font: inherit;
    font-size: var(--text-sm);
    outline: none;
  }

  .results {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: var(--space-1);
  }

  .results button {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--space-4);
    width: 100%;
    padding: var(--space-3) var(--space-4);
    border: none;
    border-radius: var(--radius-md);
    background: transparent;
    color: var(--text-primary);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .results button.picked {
    background: var(--surface-3);
  }

  .what {
    font-weight: var(--weight-medium);
  }

  .where {
    color: var(--text-muted);
    font-size: var(--text-sm);
  }

  .none {
    color: var(--text-muted);
  }

  .scrim {
    position: fixed;
    inset: 0;
    z-index: 250;
    display: grid;
    place-items: center;
    padding: var(--space-6);
    background: var(--scrim);
    animation: fade var(--duration-normal) var(--ease-standard);
  }

  .dialog {
    display: flex;
    flex-direction: column;
    width: min(980px, 100%);
    height: min(720px, 100%);
    overflow: hidden;
    border: var(--border-width) solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--float-bg);
    backdrop-filter: var(--float-blur);
    box-shadow: var(--shadow-dialog), var(--rim);
    outline: none;
    animation: pop var(--duration-slow) var(--ease-emphasized);
  }

  header {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-4) var(--space-5);
    border-bottom: var(--border-width) solid var(--border);
  }

  .gear {
    display: grid;
    color: var(--accent);
  }

  h2 {
    flex: 1;
    font-family: var(--font-display);
    font-size: var(--text-lg);
  }

  .close {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border: none;
    border-radius: var(--radius-pill);
    background: transparent;
    color: var(--text-secondary);
    cursor: pointer;
  }

  .close:hover {
    background: var(--surface-3);
    color: var(--text-primary);
  }

  .body {
    display: flex;
    flex: 1;
    min-height: 0;
  }

  nav {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: var(--space-1);
    width: 240px;
    padding: var(--space-3);
    overflow-y: auto;
    border-right: var(--border-width) solid var(--border);
  }

  nav button {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
    border: var(--border-width) solid transparent;
    border-radius: var(--radius-md);
    background: transparent;
    color: var(--text-secondary);
    font-family: var(--button-font);
    font-weight: var(--weight-medium);
    letter-spacing: var(--button-tracking);
    text-align: left;
    cursor: pointer;
    transition:
      background var(--duration-fast) var(--ease-standard),
      color var(--duration-fast) var(--ease-standard);
  }

  nav button:hover {
    background: var(--surface-2);
    color: var(--text-primary);
  }

  nav button.selected {
    border-color: var(--border);
    background: var(--surface-2);
    color: var(--text-primary);
  }

  .chip {
    display: grid;
    flex: none;
    place-items: center;
    width: 34px;
    height: 34px;
    border-radius: var(--radius-sm);
    background: var(--surface-3);
    color: var(--text-secondary);
  }

  nav button.selected .chip {
    background: var(--selected-bg);
    color: var(--on-selected);
  }

  .name {
    text-transform: var(--button-case);
    font-size: var(--button-size);
  }

  .page {
    flex: 1;
    min-width: 0;
    padding: var(--space-5) var(--space-6) var(--space-6);
    overflow-y: auto;
  }

  h1 {
    margin-bottom: var(--space-4);
    font-family: var(--font-display);
    font-size: var(--text-2xl);
  }

  @media (max-width: 720px) {
    .scrim {
      padding: 0;
    }

    .dialog {
      height: 100%;
      border-radius: 0;
    }

    nav {
      width: 64px;
    }

    .name {
      display: none;
    }
  }

  @keyframes fade {
    from {
      opacity: 0;
    }
  }

  @keyframes pop {
    from {
      opacity: 0;
      transform: translateY(8px) scale(0.98);
    }
  }
</style>
