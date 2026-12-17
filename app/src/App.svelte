<script lang="ts">
  import { onMount } from "svelte";
  import PlayerBar from "./components/PlayerBar.svelte";
  import QueuePanel from "./components/QueuePanel.svelte";
  import { getSettings, player, saveSettings } from "./lib/api";
  import { playerStore } from "./lib/player.svelte";
  import { applyTheme } from "./lib/theme";
  import { defaultSettings, type Settings } from "./lib/types";
  import Library from "./screens/Library.svelte";
  import Home from "./screens/Home.svelte";
  import Search from "./screens/Search.svelte";
  import SettingsScreen from "./screens/Settings.svelte";
  import YouTubePage from "./screens/YouTubePage.svelte";
  import { youtube } from "./lib/youtube.svelte";

  type Screen = "home" | "search" | "library" | "settings";

  const nav: { id: Screen; label: string }[] = [
    { id: "home", label: "Home" },
    { id: "search", label: "Search" },
    { id: "library", label: "Library" },
    { id: "settings", label: "Settings" },
  ];

  let screen = $state<Screen>("home");
  /** Bumped to put the cursor in the search box. */
  let searchFocus = $state(0);

  function openSearch() {
    youtube.closePages();
    screen = "search";
    searchFocus++;
  }

  function go(to: Screen) {
    youtube.closePages();
    screen = to;
  }

  const openPage = $derived(youtube.pages.at(-1) ?? null);
  const backLabel = $derived(
    youtube.pages.length > 1 ? "Back" : (nav.find((n) => n.id === screen)?.label ?? "Back"),
  );

  // Each page opened scrolls back to the top.
  let content: HTMLElement | undefined = $state();
  $effect(() => {
    void youtube.pages.length;
    content?.scrollTo({ top: 0 });
  });
  let queueOpen = $state(false);
  let dismissedError = $state<string | null>(null);
  const playerError = $derived(
    playerStore.state.error && playerStore.state.error !== dismissedError
      ? playerStore.state.error
      : null,
  );
  let settings = $state<Settings>({ ...defaultSettings });
  let error = $state<string | null>(null);

  $effect(() => applyTheme(settings.theme));

  onMount(() => {
    getSettings()
      .then((s) => (settings = s))
      .catch((e) => (error = `Could not load settings: ${String(e)}`));
    const disconnect = Promise.all([playerStore.connect(), youtube.connect()]);
    return () => void disconnect.then((ds) => ds.forEach((d) => d()));
  });

  // Whether the last thing the user did was point and click, as opposed to using the keyboard.
  let pointing = false;

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Tab") pointing = false;
    const target = e.target as HTMLElement | null;
    // Ctrl+F (Cmd+F on macOS) searches from anywhere.
    if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === "f") {
      e.preventDefault();
      openSearch();
      return;
    }
    const typing =
      target?.closest("input, textarea, select, [contenteditable]") !== null &&
      (target as HTMLInputElement).type !== "range";
    if (typing || e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key === "/") {
      e.preventDefault();
      openSearch();
      return;
    }
    // A button reached with the keyboard keeps Space for itself; one that was just clicked
    // does not, so Space after clicking Play pauses.
    const keyboardButton = target instanceof HTMLButtonElement && !pointing;
    if (e.code === "Space" && !keyboardButton) {
      e.preventDefault();
      if (target instanceof HTMLButtonElement) target.blur();
      void player.toggle();
    }
  }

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

<svelte:window {onkeydown} onpointerdown={() => (pointing = true)} />

<div class="shell" class:with-queue={queueOpen}>
  <nav class="sidebar" aria-label="Main">
    <div class="brand">Melo</div>
    {#each nav as item (item.id)}
      <button
        class="nav-item"
        class:active={screen === item.id}
        aria-current={screen === item.id && !openPage ? "page" : undefined}
        onclick={() => (item.id === "search" ? openSearch() : go(item.id))}
      >
        {item.label}
      </button>
    {/each}
  </nav>

  <main class="content" bind:this={content}>
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
    {#if playerError}
      <p class="error" role="alert">
        {playerError}
        <button class="dismiss" onclick={() => (dismissedError = playerError)}>Dismiss</button>
      </p>
    {/if}
    {#if youtube.error}
      <p class="error" role="alert">
        {youtube.error}
        <button class="dismiss" onclick={() => (youtube.error = null)}>Dismiss</button>
      </p>
    {/if}
    <!-- Screens stay mounted under an open page, so going back finds them as they were. -->
    {#if openPage}
      <YouTubePage browse={openPage} {backLabel} />
    {/if}
    <div class="screen" hidden={openPage !== null}>
    {#if screen === "settings"}
      <SettingsScreen {settings} onchange={update} />
    {:else if screen === "library"}
      <Library />
    {:else if screen === "search"}
      <Search focus={searchFocus} />
    {:else}
      <Home />
    {/if}
    </div>
  </main>

  {#if queueOpen}
    <QueuePanel onclose={() => (queueOpen = false)} />
  {/if}

  <PlayerBar {queueOpen} ontogglequeue={() => (queueOpen = !queueOpen)} />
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

  .shell.with-queue {
    grid-template-columns: var(--sidebar-width) 1fr 340px;
    grid-template-areas:
      "sidebar content queue"
      "player player player";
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

  .error {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-3) var(--space-4);
    border-radius: var(--radius-md);
    background: color-mix(in srgb, #e5484d 15%, transparent);
    margin: 0 0 var(--space-4);
  }
  .dismiss {
    margin-left: auto;
    border: none;
    background: transparent;
    color: var(--text-secondary);
    cursor: pointer;
  }
</style>
