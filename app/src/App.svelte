<script lang="ts">
  import { onMount } from "svelte";
  import { getSettings, saveSettings } from "./lib/api";
  import { applyTheme } from "./lib/theme";
  import { defaultSettings, type Settings } from "./lib/types";
  import Placeholder from "./screens/Placeholder.svelte";
  import SettingsScreen from "./screens/Settings.svelte";

  type Screen = "home" | "search" | "library" | "settings";

  const nav: { id: Screen; label: string }[] = [
    { id: "home", label: "Home" },
    { id: "search", label: "Search" },
    { id: "library", label: "Library" },
    { id: "settings", label: "Settings" },
  ];

  let screen = $state<Screen>("home");
  let settings = $state<Settings>({ ...defaultSettings });
  let error = $state<string | null>(null);

  $effect(() => applyTheme(settings.theme));

  onMount(async () => {
    try {
      settings = await getSettings();
    } catch (e) {
      error = `Could not load settings: ${String(e)}`;
    }
  });

  async function update(next: Settings) {
    const previous = settings;
    settings = next;
    try {
      settings = await saveSettings(next);
      error = null;
    } catch (e) {
      settings = previous;
      error = `Could not save settings: ${String(e)}`;
    }
  }
</script>

<div class="shell">
  <nav class="sidebar" aria-label="Main">
    <div class="brand">Melo</div>
    {#each nav as item (item.id)}
      <button
        class="nav-item"
        class:active={screen === item.id}
        aria-current={screen === item.id ? "page" : undefined}
        onclick={() => (screen = item.id)}
      >
        {item.label}
      </button>
    {/each}
  </nav>

  <main class="content">
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
    {#if screen === "settings"}
      <SettingsScreen {settings} onchange={update} />
    {:else}
      <Placeholder title={nav.find((n) => n.id === screen)?.label ?? ""} />
    {/if}
  </main>

  <footer class="player" aria-label="Player">
    <span class="muted">Nothing playing</span>
  </footer>
</div>

<style>
  .shell {
    display: grid;
    grid-template-columns: var(--sidebar-width) 1fr;
    grid-template-rows: 1fr var(--player-height);
    grid-template-areas:
      "sidebar content"
      "player player";
    height: 100%;
  }

  .sidebar {
    grid-area: sidebar;
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    padding: var(--space-4) var(--space-3);
    background: var(--surface-1);
    border-right: 1px solid var(--border);
  }

  .brand {
    font-size: var(--text-xl);
    font-weight: var(--weight-bold);
    padding: var(--space-2) var(--space-3) var(--space-4);
  }

  .nav-item {
    text-align: left;
    padding: var(--space-2) var(--space-3);
    border: none;
    border-radius: var(--radius-md);
    background: transparent;
    color: var(--text-secondary);
    font-weight: var(--weight-medium);
    cursor: pointer;
    transition: background-color var(--duration-fast) var(--ease-standard);
  }

  .nav-item:hover {
    background: var(--surface-2);
    color: var(--text-primary);
  }

  .nav-item.active {
    background: color-mix(in srgb, var(--accent) 16%, transparent);
    color: var(--text-primary);
  }

  .content {
    grid-area: content;
    overflow-y: auto;
    padding: var(--space-6);
  }

  .player {
    grid-area: player;
    display: flex;
    align-items: center;
    padding: 0 var(--space-5);
    background: var(--surface-1);
    border-top: 1px solid var(--border);
  }

  .muted {
    color: var(--text-muted);
  }

  .error {
    padding: var(--space-3) var(--space-4);
    border-radius: var(--radius-md);
    background: color-mix(in srgb, #e5484d 15%, transparent);
    margin: 0 0 var(--space-4);
  }
</style>
