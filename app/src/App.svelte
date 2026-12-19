<script lang="ts">
  import { t, setLanguage } from "./lib/i18n.svelte";
  import { onMount } from "svelte";
  import Icon, { type IconName } from "./components/Icon.svelte";
  import LyricsPanel from "./components/LyricsPanel.svelte";
  import NowPlaying from "./components/NowPlaying.svelte";
  import PlayerBar from "./components/PlayerBar.svelte";
  import QueuePanel from "./components/QueuePanel.svelte";
  import { setAccent } from "./lib/accent";
  import {
    artUrl,
    coverColour,
    crashReport,
    dismissCrash,
    exportLogs,
    getSettings,
    installUpdate,
    onLink,
    onUpdate,
    player,
    saveSettings,
    youtubePlayId,
  } from "./lib/api";
  import { playerStore } from "./lib/player.svelte";
  import { searchStore } from "./lib/search.svelte";
  import { applyTheme } from "./lib/theme";
  import {
    defaultSettings,
    type CrashInfo,
    type MeloLink,
    type Panel,
    type Settings,
    type UpdateInfo,
  } from "./lib/types";
  import Library from "./screens/Library.svelte";
  import Home from "./screens/Home.svelte";
  import Search from "./screens/Search.svelte";
  import SettingsScreen from "./screens/Settings.svelte";
  import YouTubePage from "./screens/YouTubePage.svelte";
  import TogetherScreen from "./screens/Together.svelte";
  import { together } from "./lib/together.svelte";
  import { youtube } from "./lib/youtube.svelte";
  import { spotify } from "./lib/spotify.svelte";
  import { downloads } from "./lib/downloads.svelte";
  import { addons } from "./lib/addons.svelte";

  type Screen = "home" | "search" | "library" | "together" | "settings";

  const nav: { id: Screen; label: string; icon: IconName }[] = [
    { id: "home", label: "Home", icon: "home" },
    { id: "search", label: "Search", icon: "search" },
    { id: "library", label: "Library", icon: "library" },
    { id: "together", label: "Together", icon: "users" },
    { id: "settings", label: "Settings", icon: "settings" },
  ];

  let screen = $state<Screen>("home");
  /** Bumped to put the cursor in the search box. */
  let searchFocus = $state(0);

  function openSearch() {
    youtube.closePages();
    spotify.close();
    screen = "search";
    searchFocus++;
  }

  function go(to: Screen) {
    youtube.closePages();
    spotify.close();
    screen = to;
  }

  const openPage = $derived(youtube.pages.at(-1) ?? null);
  const backLabel = $derived(
    youtube.pages.length > 1 ? t("Back") : t(nav.find((n) => n.id === screen)?.label ?? "Back"),
  );

  // Each page opened scrolls back to the top.
  let content: HTMLElement | undefined = $state();
  $effect(() => {
    void youtube.pages.length;
    void spotify.open?.playlist.uri;
    content?.scrollTo({ top: 0 });
  });

  let panel = $state<Panel | null>(null);
  let stage = $state(false);
  function togglePanel(which: Panel) {
    panel = panel === which ? null : which;
  }

  /** The player error last dismissed, by number: a repeat of the same message still shows. */
  let dismissedError = $state(0);
  const playerError = $derived(
    playerStore.state.error && playerStore.state.error_id > dismissedError
      ? playerStore.state.error
      : null,
  );
  let settings = $state<Settings>({ ...defaultSettings });
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let crash = $state<CrashInfo | null>(null);

  /** Clears the passing messages: they belong to the screen they came up on. */
  function clearMessages() {
    notice = null;
    error = null;
    youtube.error = null;
    spotify.error = null;
    dismissedError = playerStore.state.error_id;
  }

  // Passing messages go away on their own after a while, and when you move to another screen,
  // so they never pile up.
  $effect(() => {
    void screen;
    void openPage;
    return () => clearMessages();
  });
  function expire(clear: () => void, ms: number) {
    const timer = setTimeout(clear, ms);
    return () => clearTimeout(timer);
  }
  $effect(() => (notice ? expire(() => (notice = null), 8000) : undefined));
  // The room's passing lines show like any other notice.
  $effect(() => {
    if (together.notice) {
      notice = together.notice;
      together.notice = null;
    }
  });
  $effect(() => (error ? expire(() => (error = null), 12000) : undefined));
  $effect(() => (youtube.error ? expire(() => (youtube.error = null), 12000) : undefined));
  $effect(() => (spotify.error ? expire(() => (spotify.error = null), 12000) : undefined));
  $effect(() => {
    const shown = playerError ? playerStore.state.error_id : 0;
    return shown ? expire(() => (dismissedError = shown), 12000) : undefined;
  });
  let update = $state<UpdateInfo | null>(null);
  let updating = $state(false);

  $effect(() => applyTheme(settings.theme));
  $effect(() => setLanguage(settings.language));
  $effect(() => {
    document.documentElement.dataset.surface = settings.surface_style;
  });
  const glass = $derived(settings.surface_style !== "solid");
  const backdrop = $derived.by(() => {
    const t = playerStore.state.track;
    return t ? (artUrl(t.art) ?? t.art_url) : null;
  });

  // The accent follows the cover playing, when that setting is on.
  const art = $derived(playerStore.state.track?.art ?? null);
  $effect(() => {
    if (!settings.colour_from_cover) {
      setAccent(null);
      return;
    }
    if (!art) return;
    let stale = false;
    coverColour(art)
      .then((hex) => {
        if (!stale && hex) setAccent(hex);
      })
      .catch(() => {});
    return () => (stale = true);
  });
  // Nothing playing means no cover to follow.
  $effect(() => {
    if (!playerStore.state.track) setAccent(null);
  });

  onMount(() => {
    getSettings()
      .then((s) => (settings = s))
      .catch((e) => (error = t("Could not load settings: {error}", { error: String(e) })));
    crashReport()
      .then((c) => (crash = c))
      .catch(() => {});
    const disconnect = Promise.all([
      playerStore.connect(),
      youtube.connect(),
      spotify.refreshSession().then(() => () => {}),
      together.connect(),
      downloads.connect(),
      addons.connect(),
      onLink(openLink).then((u) => () => u()),
      onUpdate((u) => (update = u)).then((u) => () => u()),
    ]);
    return () => void disconnect.then((ds) => ds.forEach((d) => d()));
  });

  function openLink(link: MeloLink) {
    stage = false;
    switch (link.kind) {
      case "search":
        openSearch();
        void searchStore.search(link.query);
        break;
      case "browse":
        youtube.open({ browse_id: link.browse_id, params: null });
        break;
      case "play":
        youtubePlayId(link.video_id).catch((e) => (error = t("Could not play the link: {error}", { error: String(e) })));
        break;
      case "together":
        together.invite = link.server
          ? `melo://together/${link.code}?server=${encodeURIComponent(link.server)}`
          : link.code;
        go("together");
        break;
    }
  }

  async function sendLogs() {
    try {
      const saved = await exportLogs();
      if (saved) notice = t("Logs saved to {path}. Send that file with your report.", { path: saved });
      if (saved && crash) await closeCrash();
    } catch (e) {
      error = t("Could not export the logs: {error}", { error: String(e) });
    }
  }

  async function closeCrash() {
    if (crash) await dismissCrash(crash.at).catch(() => {});
    crash = null;
  }

  async function runUpdate() {
    updating = true;
    try {
      await installUpdate();
    } catch (e) {
      error = String(e);
      updating = false;
    }
  }

  // Whether the last thing the user did was point and click, as opposed to using the keyboard.
  let pointing = false;

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Tab") pointing = false;
    const target = e.target as HTMLElement | null;
    // Ctrl+F (Cmd+F on macOS) searches from anywhere.
    if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === "f") {
      e.preventDefault();
      stage = false;
      openSearch();
      return;
    }
    const typing =
      target?.closest("input, textarea, select, [contenteditable]") !== null &&
      (target as HTMLInputElement).type !== "range";
    if (typing || e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key === "/") {
      e.preventDefault();
      stage = false;
      openSearch();
      return;
    }
    if (e.key === "l" || e.key === "L") {
      e.preventDefault();
      togglePanel("lyrics");
      return;
    }
    if (e.key === "q" || e.key === "Q") {
      e.preventDefault();
      togglePanel("queue");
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

  async function updateSettings(next: Settings) {
    const previous = settings;
    settings = next;
    try {
      settings = await saveSettings(next);
      error = null;
    } catch (e) {
      settings = previous;
      error = t("Could not save settings: {error}", { error: String(e) });
    }
  }
</script>

<svelte:window {onkeydown} onpointerdown={() => (pointing = true)} />

{#if glass}
  <!-- Liquid Glass: the cover playing, blurred, behind every see-through surface. -->
  <div class="backdrop" aria-hidden="true">
    {#if backdrop}<img src={backdrop} alt="" referrerpolicy="no-referrer" />{/if}
    <span class="veil"></span>
  </div>
{/if}

<div class="shell" class:with-panel={panel !== null}>
  <nav class="sidebar" aria-label={t("Main")}>
    <div class="brand">{t("Melo")}</div>
    {#each nav as item (item.id)}
      <button
        class="nav-item"
        class:active={screen === item.id}
        aria-current={screen === item.id && !openPage ? "page" : undefined}
        onclick={() => {
          stage = false;
          if (item.id === "search") openSearch();
          else go(item.id);
        }}
      >
        <Icon name={item.icon} size={20} />
        {t(item.label)}
      </button>
    {/each}
  </nav>

  <main class="content" bind:this={content}>
    <!-- Screens stay mounted under an open page, so going back finds them as they were. -->
    {#if openPage}
      <YouTubePage browse={openPage} {backLabel} />
    {/if}
    <div class="screen" hidden={openPage !== null}>
      {#if screen === "settings"}
        <SettingsScreen {settings} onchange={updateSettings} onexportlogs={sendLogs} />
      {:else if screen === "together"}
        <TogetherScreen />
      {:else if screen === "library"}
        <Library />
      {:else if screen === "search"}
        <Search focus={searchFocus} />
      {:else}
        <Home />
      {/if}
    </div>
  </main>

  {#if panel === "queue"}
    <QueuePanel onclose={() => (panel = null)} />
  {:else if panel === "lyrics"}
    <LyricsPanel
      onclose={() => (panel = null)}
      onexpand={() => {
        panel = null;
        stage = true;
      }}
    />
  {/if}

  {#if stage}
    <NowPlaying onclose={() => (stage = false)} />
  {/if}

    <div class="notices" aria-live="polite">
    {#if crash}
      <div class="error-box" role="alert">
        <span class="grow">{t("Melo closed unexpectedly last time. Exporting the logs helps find out why.")}</span>
        <button class="secondary" onclick={sendLogs}>{t("Export logs")}</button>
        <button class="text-button" onclick={closeCrash}>{t("Dismiss")}</button>
      </div>
    {/if}
    {#if update}
      <div class="notice-box" role="status">
        <span class="grow">{t("Melo {version} is ready to install.", { version: update.version })}</span>
        <button class="primary" disabled={updating} onclick={runUpdate}
          >{updating ? t("Installing") : t("Install and restart")}</button
        >
        <button class="text-button" onclick={() => (update = null)}>{t("Later")}</button>
      </div>
    {/if}
    {#if notice}
      <div class="notice-box" role="status">
        <span class="grow">{notice}</span>
        <button class="text-button" onclick={() => (notice = null)}>{t("Dismiss")}</button>
      </div>
    {/if}
    {#if error}
      <div class="error-box" role="alert">
        <span class="grow">{error}</span>
        <button class="text-button" onclick={() => (error = null)}>{t("Dismiss")}</button>
      </div>
    {/if}
    {#if playerError}
      <div class="error-box" role="alert">
        <span class="grow">{playerError}</span>
        <button class="text-button" onclick={() => (dismissedError = playerStore.state.error_id)}>{t("Dismiss")}</button>
      </div>
    {/if}
    {#if youtube.error}
      <div class="error-box" role="alert">
        <span class="grow">{youtube.error}</span>
        <button class="text-button" onclick={() => (youtube.error = null)}>{t("Dismiss")}</button>
      </div>
    {/if}
    {#if spotify.error}
      <div class="error-box" role="alert">
        <span class="grow">{spotify.error}</span>
        <button class="text-button" onclick={() => (spotify.error = null)}>{t("Dismiss")}</button>
      </div>
    {/if}
  </div>

  <PlayerBar {panel} {stage} onpanel={togglePanel} onexpand={() => (stage = !stage)} />
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: -1;
    overflow: hidden;
    background:
      radial-gradient(circle at 15% 20%, color-mix(in srgb, var(--accent) 45%, transparent), transparent 55%),
      radial-gradient(circle at 85% 85%, color-mix(in srgb, var(--accent-strong) 35%, transparent), transparent 50%),
      var(--glass-base);
  }

  .backdrop img {
    position: absolute;
    inset: -15%;
    width: 130%;
    height: 130%;
    object-fit: cover;
    filter: blur(var(--glass-blur, 80px)) saturate(var(--glass-saturate, 1.5));
    transition: opacity var(--duration-slow) var(--ease-standard);
  }

  .veil {
    position: absolute;
    inset: 0;
    background: var(--glass-veil);
    opacity: var(--glass-veil-strength, 1);
  }

  .shell {
    display: grid;
    grid-template-columns: var(--sidebar-width) 1fr;
    grid-template-rows: 1fr var(--player-height);
    grid-template-areas:
      "sidebar content"
      "player player";
    height: 100%;
  }

  .shell.with-panel {
    grid-template-columns: var(--sidebar-width) 1fr var(--panel-width);
    grid-template-areas:
      "sidebar content panel"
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
    display: flex;
    align-items: center;
    gap: var(--space-3);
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

  .nav-item.active :global(svg) {
    color: var(--accent);
  }

  .content {
    grid-area: content;
    overflow-y: auto;
    padding: var(--space-6);
  }

  /* Messages float above the page, bottom right, so they never push it down under the
     pointer. */
  .notices {
    position: fixed;
    right: var(--space-5);
    bottom: calc(var(--player-height) + var(--space-4));
    z-index: 40;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    width: min(440px, calc(100vw - var(--sidebar-width) - var(--space-7)));
    pointer-events: none;
  }

  .notices > :global(*) {
    pointer-events: auto;
    box-shadow: 0 8px 24px rgb(0 0 0 / 20%);
    animation: toast-in var(--duration-normal) var(--ease-emphasized);
  }

  /* Solid, so the page under them doesn't show through. */
  .notices > :global(.error-box) {
    background: color-mix(in srgb, var(--danger) 18%, var(--surface-1));
  }

  .notices > :global(.notice-box) {
    background: color-mix(in srgb, var(--accent) 16%, var(--surface-1));
  }

  @keyframes toast-in {
    from {
      transform: translateY(8px);
      opacity: 0;
    }
  }
</style>
