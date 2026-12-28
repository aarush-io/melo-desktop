<script lang="ts">
  import { t, setLanguage } from "./lib/i18n.svelte";
  import { onMount, untrack } from "svelte";
  import CommandPalette, { type Command } from "./components/CommandPalette.svelte";
  import Sidebar from "./components/Sidebar.svelte";
  import Splitter from "./components/Splitter.svelte";
  import ContextMenu from "./components/ContextMenu.svelte";
  import TitleBar from "./components/TitleBar.svelte";
  import WindowEdges from "./components/WindowEdges.svelte";
  import LyricsPanel from "./components/LyricsPanel.svelte";
  import LyricsPicker from "./components/LyricsPicker.svelte";
  import ShareCard from "./components/ShareCard.svelte";
  import SignInRefused from "./components/youtube/SignInRefused.svelte";
  import { lyricsStore, NUDGE_MS } from "./lib/lyrics.svelte";
  import Notes from "./components/Notes.svelte";
  import LikeSignIn from "./components/youtube/LikeSignIn.svelte";
  import PlaylistPicker from "./components/youtube/PlaylistPicker.svelte";
  import DeletePlaylist from "./components/youtube/DeletePlaylist.svelte";
  import { playlists } from "./lib/playlists.svelte";
  import { likeable, likes } from "./lib/likes.svelte";
  import { findHere } from "./lib/song-list.svelte";
  import { notes } from "./lib/notes.svelte";
  import NowPlaying from "./components/NowPlaying.svelte";
  import PlayerBar from "./components/PlayerBar.svelte";
  import QueuePanel from "./components/QueuePanel.svelte";
  import { accentSource, setAccent } from "./lib/accent";
  import { applyFont } from "./lib/fonts";
  import { trackColour } from "./lib/palette";
  import {
    artUrl,
    systemAccent,
    crashReport,
    dismissCrash,
    exportLogs,
    getSettings,
    installUpdate,
    miniPlayer,
    changeDesktopLyrics,
    getDesktopLyrics,
    onLink,
    onUpdate,
    whatsNew,
    player,
    saveSettings,
    youtubePlayId,
  } from "./lib/api";
  import { playerStore } from "./lib/player.svelte";
  import { searchStore } from "./lib/search.svelte";
  import { applyStyle } from "./lib/style";
  import { clearVeil, updateVeil } from "./lib/glass";
  import { applyTheme, onThemeChange } from "./lib/theme";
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
  import SettingsDialog from "./components/SettingsDialog.svelte";
  import YouTubePage from "./screens/YouTubePage.svelte";
  import TogetherScreen from "./screens/Together.svelte";
  import { together } from "./lib/together.svelte";
  import { youtube } from "./lib/youtube.svelte";
  import { spotify } from "./lib/spotify.svelte";
  import { downloads } from "./lib/downloads.svelte";
  import { addons } from "./lib/addons.svelte";
  import { ctrl } from "./lib/keys";
  import { layout, PANEL_MAX, PANEL_MIN } from "./lib/layout.svelte";
  import { demo, demoView } from "./lib/demo";
  import { applyPack, clearPack, syncPacks } from "./lib/pack-apply";
  import { packStore } from "./lib/packs.svelte";
  import { nav, type Screen } from "./lib/nav.svelte";
  import { pinStore } from "./lib/pins.svelte";
  import { appWindow, ownControls } from "./lib/window.svelte";
  import { uiScale } from "./lib/ui-scale.svelte";
  import { applyMotion, withTransition } from "./lib/motion";
  import { SETTINGS_INDEX } from "./lib/settings-index";
  import { settingsDialog } from "./lib/settings-dialog.svelte";

  const screenLabels: Record<Screen, string> = {
    home: "Home",
    search: "Search",
    library: "Library",
    together: "Together",
    settings: "Settings",
  };
  const screen = $derived(nav.screen);
  /** Bumped to put the cursor in the search box. */
  let searchFocus = $state(0);
  let palette = $state(false);

  function openSearch() {
    nav.go("search");
    searchFocus++;
  }

  function go(to: Screen) {
    nav.go(to);
  }

  // Every change of place is remembered for Back and Forward.
  $effect(() => nav.record(nav.here()));

  const openPage = $derived(youtube.pages.at(-1) ?? null);
  const backLabel = $derived(
    youtube.pages.length > 1 ? t("Back") : t(screenLabels[screen]),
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
  /** The update that just installed this version, shown once. */
  let installed = $state<UpdateInfo | null>(null);
  let updating = $state(false);

  $effect(() => applyTheme(settings.theme));
  $effect(() => setLanguage(settings.language));
  // Installed packs are read once; every pack's tokens are written so any can be previewed.
  onMount(() => void packStore.load());
  $effect(() => syncPacks(packStore.previewable));
  // The look is a pack's base style with the pack on top, or the chosen style alone. (The demo
  // address can try a pack too: ?demo&pack=sunset.)
  const activePack = $derived(
    packStore.find((demo && new URLSearchParams(location.search).get("pack")) || settings.pack),
  );
  $effect(() => {
    if (activePack) applyPack(activePack, settings.glass_frosted);
    else {
      clearPack();
      applyStyle(settings.style, settings.glass_frosted, settings.dot_monochrome);
    }
  });
  const glass = $derived(!activePack && settings.style === "liquid_glass");

  // Liquid Glass's veil follows the cover playing, so words stay readable over any cover. It
  // is worked out again when the theme, the kind of glass or the song changes.
  let themeChanges = $state(0);
  // untracked: this runs inside the effect that applies the theme, which must not depend on it.
  $effect(() => onThemeChange(() => untrack(() => themeChanges++)));
  $effect(() => {
    void themeChanges;
    void settings.theme;
    void settings.glass_frosted;
    if (!glass) {
      clearVeil();
      return;
    }
    const track = playerStore.state.track;
    let stale = false;
    void updateVeil(track?.art ?? null, track !== null, () => stale);
    return () => (stale = true);
  });
  const backdrop = $derived.by(() => {
    const t = playerStore.state.track;
    return t ? (artUrl(t.art) ?? t.art_url) : null;
  });

  // The accent: the style's own, the cover's, the system's or one picked.
  // The cover, as the art cache's name or failing that its web address.
  const cover = $derived.by(() => {
    const t = playerStore.state.track;
    return t ? { art: t.art, art_url: t.art_url } : null;
  });
  const coverKey = $derived(cover ? `${cover.art ?? ""}|${cover.art_url ?? ""}` : "");
  const source = $derived(accentSource(settings));
  $effect(() => {
    // Dot and theme packs keep their own accent.
    if (source === "style" || settings.style === "dot" || activePack) {
      setAccent(null);
      return;
    }
    if (source === "custom") {
      setAccent(settings.accent_custom || null);
      return;
    }
    if (source === "system") {
      let stale = false;
      const read = () =>
        systemAccent()
          .then((hex) => !stale && setAccent(hex))
          .catch(() => {});
      void read();
      // Windows may change it while Melo is open; it is read again on coming back.
      window.addEventListener("focus", read);
      return () => {
        stale = true;
        window.removeEventListener("focus", read);
      };
    }
    void coverKey;
    if (!cover) return;
    let stale = false;
    trackColour(untrack(() => cover!))
      .then((hex) => {
        if (!stale && hex) setAccent(hex);
      })
      .catch(() => {});
    return () => (stale = true);
  });
  // Nothing playing means no cover to follow.
  $effect(() => {
    if (!playerStore.state.track && source === "cover") setAccent(null);
  });

  // Demo mode can open a screen straight away, for the style gallery.
  onMount(() => {
    const view = demoView();
    if (!view) return;
    if (view === "now") stage = true;
    else if (view === "lyrics" || view === "queue") panel = view;
    else if (["home", "search", "library", "together", "settings"].includes(view)) nav.go(view as Screen);
  });

  onMount(() => {
    getSettings()
      .then((s) => (settings = s))
      .catch((e) => (error = t("Could not load settings: {error}", { error: String(e) })));
    crashReport()
      .then((c) => (crash = c))
      .catch(() => {});
    whatsNew()
      .then((w) => (installed = w))
      .catch(() => {});
    const disconnect = Promise.all([
      playerStore.connect(),
      // Before likes, which may open the picker once signed in.
      playlists.connect(),
      likes.connect(),
      youtube.connect(),
      spotify.refreshSession().then(() => () => {}),
      together.connect(),
      downloads.connect(),
      addons.connect(),
      pinStore.connect(),
      appWindow.connect(),
      uiScale.connect(),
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

  // Hearts need the network. The one for the song playing may have to ask whether it is liked.
  let online = $state(navigator.onLine);
  $effect(() => {
    likes.offline = settings.offline_mode || !online;
  });
  $effect(() => {
    const song = likeable(playerStore.state.track);
    void youtube.accountChanges;
    void likes.offline;
    if (song) untrack(() => void likes.look(song.id));
  });

  $effect(() => applyMotion(settings.motion));
  $effect(() => void applyFont(settings.font));

  // The interface size follows the display the window is on.
  $effect(() => uiScale.apply(uiScale.percentFor(settings)));

  // Ctrl+plus, Ctrl+minus and Ctrl+0 change the size; a small note says what it is now and
  // offers to put it back.
  let sized = $state<{ percent: number; before: Settings } | null>(null);
  $effect(() => (sized ? expire(() => (sized = null), 3000) : undefined));
  function resize(percent: number) {
    const now = uiScale.percentFor(settings);
    if (percent === now) return;
    const before = sized?.before ?? settings;
    void updateSettings(uiScale.withPercent(settings, percent));
    sized = { percent, before };
  }
  function undoResize() {
    if (!sized) return;
    void updateSettings(sized.before);
    sized = null;
  }

  // Whether the last thing the user did was point and click, as opposed to using the keyboard.
  let pointing = false;

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Tab") pointing = false;
    const target = e.target as HTMLElement | null;
    // Ctrl+F (Cmd+F on macOS) searches from anywhere.
    if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === "f") {
      e.preventDefault();
      // With Shift, in the list that is open.
      if (e.shiftKey) {
        if (!stage) findHere();
        return;
      }
      stage = false;
      openSearch();
      return;
    }
    const mod = (e.ctrlKey || e.metaKey) && !e.altKey;
    // Ctrl+Z does what the newest note's Undo does. In a text box it belongs to the text.
    if (mod && !e.shiftKey && e.key.toLowerCase() === "z") {
      if (!target?.closest("input, textarea, [contenteditable]") && notes.undo()) e.preventDefault();
      return;
    }
    // Ctrl+K opens the command palette, Ctrl+B folds the sidebar, Ctrl+, opens Settings.
    if (mod && e.key.toLowerCase() === "k") {
      e.preventDefault();
      palette = !palette;
      return;
    }
    if (mod && e.key.toLowerCase() === "b") {
      e.preventDefault();
      layout.toggleSidebar();
      return;
    }
    if (mod && (e.key === "=" || e.key === "+" || e.key === "-" || e.key === "_" || e.key === "0")) {
      e.preventDefault();
      if (e.key === "0") resize(100);
      else resize(uiScale.step(settings, e.key === "-" || e.key === "_" ? -1 : 1));
      return;
    }
    if (mod && e.key === ",") {
      e.preventDefault();
      stage = false;
      go("settings");
      return;
    }
    // Alt+[ and Alt+] move this song's lyrics earlier and later; Alt+\ marks a line starting.
    if (e.altKey && !e.ctrlKey && !e.metaKey && (e.code === "BracketLeft" || e.code === "BracketRight" || e.code === "Backslash")) {
      e.preventDefault();
      if (e.code === "Backslash") lyricsStore.tap();
      else lyricsStore.nudge(e.code === "BracketLeft" ? -NUDGE_MS : NUDGE_MS);
      return;
    }
    // Alt+Left and Alt+Right go back and forward, Alt+1 to 3 open the main screens.
    if (e.altKey && !e.ctrlKey && !e.metaKey) {
      const screens: Screen[] = ["home", "search", "library"];
      const pick = screens[Number(e.key) - 1];
      if (e.key === "ArrowLeft") nav.back();
      else if (e.key === "ArrowRight") nav.forward();
      else if (pick) {
        stage = false;
        if (pick === "search") openSearch();
        else go(pick);
      } else return;
      e.preventDefault();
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
    if (e.key === "f" || e.key === "F") {
      e.preventDefault();
      likePlaying();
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

  // The mouse's side buttons go back and forward, as in a browser.
  function onmouseup(e: MouseEvent) {
    if (e.button === 3) nav.back();
    else if (e.button === 4) nav.forward();
    else return;
    e.preventDefault();
  }

  function likePlaying() {
    const track = playerStore.state.track;
    if (track) likes.toggle(likeable(track));
  }

  function show(which: Panel) {
    stage = false;
    panel = which;
  }

  const commands: Command[] = [
    { id: "home", label: "Go to Home", keys: "Alt+1", run: () => go("home") },
    { id: "search", label: "Go to Search", keys: "Alt+2", run: () => openSearch() },
    { id: "library", label: "Go to Library", keys: "Alt+3", run: () => go("library") },
    { id: "together", label: "Go to Together", run: () => go("together") },
    { id: "settings", label: "Open Settings", keys: `${ctrl}+,`, run: () => go("settings") },
    { id: "toggle", label: "Play or pause", keys: "Space", run: () => void player.toggle() },
    { id: "next", label: "Next song", run: () => void player.next() },
    { id: "previous", label: "Previous song", run: () => void player.previous() },
    {
      id: "shuffle",
      label: "Turn shuffle on or off",
      run: () => void player.setShuffle(!playerStore.state.shuffle),
    },
    { id: "like", label: "Like the song playing, or take the like away", words: "heart favourite", keys: "F", run: likePlaying },
    { id: "playlist-add", label: "Add the song playing to a playlist", run: () => playerStore.state.track && playlists.pick(likeable(playerStore.state.track)) },
    { id: "queue", label: "Show the queue", keys: "Q", run: () => show("queue") },
    { id: "lyrics", label: "Show the lyrics", keys: "L", run: () => show("lyrics") },
    { id: "stage", label: "Show the song full screen", run: () => (stage = true) },
    { id: "mini", label: "Open the mini-player", run: () => void miniPlayer(true) },
    {
      id: "desktop-lyrics",
      label: "Turn desktop lyrics on or off",
      run: () =>
        void getDesktopLyrics()
          .then((l) => changeDesktopLyrics({ on: !l.on }))
          .catch(() => {}),
    },
    { id: "fold", label: "Fold or unfold the sidebar", keys: `${ctrl}+B`, run: () => layout.toggleSidebar() },
    { id: "back", label: "Go back", keys: "Alt+Left", run: () => nav.back() },
    { id: "forward", label: "Go forward", keys: "Alt+Right", run: () => nav.forward() },
    { id: "logs", label: "Export logs", run: () => void sendLogs() },
    { id: "bigger", label: "Make the interface bigger", keys: `${ctrl}+plus`, run: () => resize(uiScale.step(settings, 1)) },
    { id: "smaller", label: "Make the interface smaller", keys: `${ctrl}+minus`, run: () => resize(uiScale.step(settings, -1)) },
    { id: "actual", label: "Interface at normal size", keys: `${ctrl}+0`, run: () => resize(100) },
    // Every setting, so Ctrl+K can go straight to one.
    ...SETTINGS_INDEX.map((s) => ({
      id: `setting:${s.label}`,
      label: s.label,
      group: "Settings",
      words: s.words,
      run: () => settingsDialog.reveal(s.group, s.label),
    })),
  ];

  function paletteSearch(query: string) {
    stage = false;
    nav.go("search");
    void searchStore.search(query);
  }
</script>

<svelte:window
  {onkeydown}
  {onmouseup}
  ononline={() => (online = true)}
  onoffline={() => (online = false)}
  onpointerdown={() => (pointing = true)}
  onresize={() => (layout.windowWidth = window.innerWidth)}
/>

{#if glass}
  <!-- Liquid Glass: the cover playing, blurred, behind every see-through surface. -->
  <div class="backdrop" class:idle={!backdrop} aria-hidden="true">
    {#if backdrop}<img src={backdrop} alt="" referrerpolicy="no-referrer" />{/if}
    <span class="veil"></span>
  </div>
{/if}

<div
  class="shell"
  class:with-panel={panel !== null && !layout.panelFloats}
  style:--sidebar-now={layout.rail ? "var(--sidebar-rail)" : `${layout.sidebarWidth}px`}
  style:--panel-now={`${layout.panelWidth}px`}
>
  <Sidebar
    pageOpen={openPage !== null}
    onpick={(to) => {
      stage = false;
      if (to === "search") openSearch();
      else go(to);
    }}
  />

  <SettingsDialog {settings} onchange={updateSettings} onexportlogs={sendLogs} />
  <LyricsPicker />
  <ShareCard latin={settings.lyrics_stage.latin} />
  <SignInRefused />

  <TitleBar {searchFocus} onpalette={() => (palette = true)} />

  <!-- Under the open song view the page area takes no part in transitions: named, it would be
       drawn above the song view while one runs, hiding its background. -->
  <main class="content" style:view-transition-name={stage ? null : "content"} bind:this={content} inert={stage}>
    <!-- Screens stay mounted under an open page, so going back finds them as they were. -->
    {#if openPage}
      <YouTubePage browse={openPage} {backLabel} />
    {/if}
    <div class="screen" hidden={openPage !== null}>
      {#if screen === "together"}
        <TogetherScreen />
      {:else if screen === "library"}
        <Library />
      {:else if screen === "search"}
        <Search />
      {:else}
        <Home />
      {/if}
    </div>
  </main>

  {#if panel !== null}
    <div class="panel-slot" class:floating={layout.panelFloats}>
      <Splitter
        label={t("Side panel")}
        width={layout.panelWidth}
        min={PANEL_MIN}
        max={PANEL_MAX}
        grows="left"
        onresize={(px) => layout.setPanelWidth(px)}
      />
      {#if panel === "queue"}
        <QueuePanel
          similarOn={settings.similar_songs}
          onsimilar={(on) => updateSettings({ ...settings, similar_songs: on })}
          onclose={() => (panel = null)}
          onpick={(p) => (panel = p)}
        />
      {:else}
        <LyricsPanel
          look={settings.lyrics_panel}
          colours={settings.lyrics_colours}
          onlook={(look) => updateSettings({ ...settings, lyrics_panel: look })}
          onclose={() => (panel = null)}
          onpick={(p) => (panel = p)}
          onexpand={() => {
            panel = null;
            stage = true;
          }}
        />
      {/if}
    </div>
  {/if}

  {#if stage}
    <NowPlaying scene={settings.scene} backdrop={settings.backdrop} onscene={(scene) => updateSettings({ ...settings, scene })} onclose={() => withTransition(() => (stage = false), "stage")} onqueue={() => show("queue")} onlyrics={() => show("lyrics")} lyricsColours={settings.lyrics_colours} lyricsLook={settings.lyrics_stage} onlyricslook={(look) => updateSettings({ ...settings, lyrics_stage: look })} />
  {/if}

    {#if sized}
      <div class="size-note" role="status">
        <span>{t("Interface size {percent}%", { percent: sized.percent })}</span>
        <button class="text-button" onclick={undoResize}>{t("Undo")}</button>
      </div>
    {/if}
    <div class="notices" class:beside={panel !== null} aria-live="polite">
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
    {#if installed}
      <div class="notice-box whats-new" role="status">
        <span class="grow">
          {t("Melo {version} is installed.", { version: installed.version })}
          {#if installed.notes}<small>{installed.notes}</small>{/if}
        </span>
        <button class="text-button" onclick={() => (installed = null)}>{t("Dismiss")}</button>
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
    <Notes />
  </div>

  <PlayerBar {panel} {stage} onpanel={togglePanel} onexpand={() => withTransition(() => (stage = !stage), "stage")} />
</div>

<LikeSignIn />
<PlaylistPicker />
<DeletePlaylist />
<ContextMenu />

{#if ownControls}
  <WindowEdges />
{/if}

{#if palette}
  <CommandPalette {commands} onsearch={paletteSearch} onclose={() => (palette = false)} />
{/if}

<style>
  .whats-new small {
    display: block;
    margin-top: 4px;
    max-height: 8rem;
    overflow-y: auto;
    white-space: pre-line;
    opacity: 0.8;
  }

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

  /* With nothing playing there is no cover to show, so the glass is lit by Melo's mint. */
  .backdrop.idle {
    background:
      radial-gradient(circle at 15% 20%, color-mix(in srgb, var(--brand-deep) 70%, transparent), transparent 55%),
      radial-gradient(circle at 85% 85%, color-mix(in srgb, var(--brand-light) 60%, transparent), transparent 50%),
      var(--glass-base);
  }

  .veil {
    position: absolute;
    inset: 0;
    background: color-mix(
      in srgb,
      var(--glass-veil) calc(var(--glass-veil-alpha, var(--glass-veil-floor)) * 100%),
      transparent
    );
    transition: background var(--duration-slow) var(--ease-standard);
  }

  .shell {
    display: grid;
    grid-template-columns: var(--sidebar-now) minmax(0, 1fr);
    grid-template-rows: var(--titlebar-height) minmax(0, 1fr) var(--player-height);
    grid-template-areas:
      "titlebar titlebar"
      "sidebar content"
      "player player";
    height: 100%;
  }

  .shell.with-panel {
    grid-template-columns: var(--sidebar-now) minmax(0, 1fr) var(--panel-now);
    grid-template-areas:
      "titlebar titlebar titlebar"
      "sidebar content panel"
      "player player player";
  }

  .panel-slot {
    grid-area: panel;
    position: relative;
    display: flex;
    min-height: 0;
  }

  .panel-slot > :global(.side-panel) {
    flex: 1;
    min-width: 0;
  }

  /* In a narrow window the panel floats over the page instead of squeezing it. */
  .panel-slot.floating {
    position: fixed;
    top: var(--titlebar-height);
    right: 0;
    bottom: var(--player-height);
    z-index: 25;
    width: var(--panel-now);
    box-shadow: var(--shadow-panel);
  }

  /* Solid in Melo's style; in Liquid Glass it blurs the page under it, so that doesn't show
     through the words. */
  .panel-slot.floating > :global(.side-panel) {
    background: var(--float-bg);
    backdrop-filter: var(--float-blur);
    box-shadow: var(--rim);
  }

  .content {
    grid-area: content;
    overflow-y: auto;
    padding: var(--space-5) var(--page-gutter) var(--space-7);
  }

  /* Messages float above the page, bottom right, so they never push it down under the
     pointer. */
  .size-note {
    position: fixed;
    top: calc(var(--titlebar-height) + var(--space-4));
    left: 50%;
    z-index: 260;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-2) var(--space-2) var(--space-4);
    border-radius: var(--radius-pill);
    background: var(--surface-1);
    color: var(--text-primary);
    box-shadow: var(--shadow-toast);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
    transform: translateX(-50%);
    animation: size-in var(--duration-normal) var(--ease-emphasized);
  }

  @keyframes size-in {
    from {
      opacity: 0;
      transform: translate(-50%, -8px);
    }
  }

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

  /* Left of an open side panel, not over it. */
  .notices.beside {
    right: calc(var(--panel-now) + var(--space-5));
    width: min(440px, calc(100vw - var(--panel-now) - var(--space-7)));
  }

  .notices > :global(*) {
    pointer-events: auto;
    box-shadow: var(--shadow-toast), var(--rim);
    backdrop-filter: var(--float-blur);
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
