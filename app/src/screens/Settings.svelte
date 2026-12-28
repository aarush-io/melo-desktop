<script lang="ts">
  import Select from "../components/Select.svelte";
  import { settingsDialog, type SettingsGroup } from "../lib/settings-dialog.svelte";
  import StylePreview from "../components/StylePreview.svelte";
  import { t, languages } from "../lib/i18n.svelte";
  import { styles } from "../lib/style";
  import { packStore } from "../lib/packs.svelte";
  import { SCALES, uiScale } from "../lib/ui-scale.svelte";
  import ColourPicker from "../components/ColourPicker.svelte";
  import LyricColours from "../components/LyricColours.svelte";
  import { changeDesktopLyrics, getDesktopLyrics, getMiniStyle, onDesktopLyrics, setMiniStyle } from "../lib/api";
  import { DESKTOP_LYRICS, desktopShades, type DesktopLyrics } from "../lib/desktop-lyrics";
  import { MINI_STYLES, type MiniStyle } from "../lib/mini";
  import { accentSource, MELO_DEFAULT, MELO_SWATCHES, pageColour, remember, setAccent } from "../lib/accent";
  import { parseCssColour, parseHex, textOn, toHex } from "../lib/colour";
  import { trackPalette } from "../lib/palette";
  import { onThemeChange } from "../lib/theme";
  import { playerStore } from "../lib/player.svelte";
  import { FONTS, loadAllFonts, MELO_FACE } from "../lib/fonts";
  import { onMount, tick } from "svelte";
  import {
    backupExport,
    backupImport,
    betaStatus,
    checkUpdate,
    findStableToGoBack,
    joinBeta,
    setUpdateChannel,
    getAppInfo,
    hotkeyProblems,
    onHotkeysChanged,
    installUpdate,
    previewSound,
    spotifySignOut,
    youtubeAccounts,
    youtubeSignIn,
    youtubeSignOut,
    youtubeUseAccount,
  } from "../lib/api";
  import { youtube } from "../lib/youtube.svelte";
  import { spotify } from "../lib/spotify.svelte";
  import SpotifySignInForm from "../components/spotify/SpotifySignInForm.svelte";
  import Equalizer from "../components/Equalizer.svelte";
  import ScrobbleAccounts from "../components/settings/ScrobbleAccounts.svelte";
  import HotkeyField from "../components/settings/HotkeyField.svelte";
  import AddonSettings from "../components/settings/AddonSettings.svelte";
  import { ctrl } from "../lib/keys";
  import {
    defaultHotkeys,
    type HotkeyAction,
  } from "../lib/types";
  import type {
    AppInfo,
    BetaStatus,
    Settings,
    StreamQuality,
    Motion,
    Scene,
    Backdrop,
    Theme,
    UpdateChannel,
    UpdateState,
    YouTubeAccount,
  } from "../lib/types";

  let {
    settings,
    onchange,
    onexportlogs,
    group = "appearance",
  }: {
    settings: Settings;
    /** Which group of settings to show. */
    group?: SettingsGroup;
    onchange: (next: Settings) => void;
    /** Saves the logs for a bug report. */
    onexportlogs: () => void;
  } = $props();

  let info = $state<AppInfo | null>(null);
  let beta = $state<BetaStatus | null>(null);

  onMount(async () => {
    info = await getAppInfo().catch(() => null);
    beta = await betaStatus().catch(() => null);
  });

  const motions: { value: Motion; label: string; hint: string }[] = [
    { value: "full", label: "Full", hint: "Every animation, at its full length" },
    { value: "calm", label: "Calm", hint: "Shorter and softer: fades and short moves, no bounces" },
    { value: "off", label: "Off", hint: "Nothing moves; changes show at once" },
  ];
  const motionHint = $derived(motions.find((m) => m.value === settings.motion)?.hint ?? "");
  const scenes: { value: Scene; label: string }[] = [
    { value: "classic", label: "Classic" },
    { value: "vinyl", label: "Vinyl" },
    { value: "cassette", label: "Cassette" },
    { value: "dot", label: "Dots" },
  ];
  const backdrops: { value: Backdrop; label: string; hint: string }[] = [
    { value: "glow", label: "Glow", hint: "A soft glow of the cover" },
    { value: "aurora", label: "Aurora", hint: "The cover's colours, drifting slowly" },
    { value: "mesh", label: "Mesh", hint: "A still blend of the cover's colours" },
    { value: "grain", label: "Grain", hint: "The cover's colour, with film grain" },
    { value: "plain", label: "Plain", hint: "Dark, with nothing behind" },
  ];
  const backdropHint = $derived(backdrops.find((b) => b.value === settings.backdrop)?.hint ?? "");
  const themes: { value: Theme; label: string }[] = [
    { value: "system", label: "System" },
    { value: "light", label: "Light" },
    { value: "dark", label: "Dark" },
    { value: "black", label: "Black" },
  ];

  const glassKinds: { frosted: boolean; label: string }[] = [
    { frosted: false, label: "Clear" },
    { frosted: true, label: "Frosted" },
  ];

  const qualities: { value: StreamQuality; label: string; hint: string }[] = [
    { value: "low", label: "Data saver", hint: "Opus at about 50 kbps, for metered networks" },
    { value: "normal", label: "Normal", hint: "AAC at about 128 kbps" },
    {
      value: "high",
      label: "High",
      hint: "The best YouTube offers: Opus at about 160 kbps, or 256 kbps with Premium",
    },
  ];
  const qualityHint = $derived(qualities.find((q) => q.value === settings.stream_quality)?.hint ?? "");

  type Toggle =
    | "dot_monochrome"
    | "normalize_volume"
    | "eq_enabled"
    | "bit_perfect"
    | "close_to_tray"
    | "remember_queue"
    | "similar_songs"
    | "discord_presence"
    | "live_count"
    | "check_updates"
    | "scrobble_now_playing"
    | "scrobble_primary_artist_only"
    | "offline_mode"
    | "direct_source_stream"
    | "global_hotkeys"
    | "lyrics_netease";
  type ToggleRow = { key: Toggle; label: string; hint: string; off?: boolean };
  // Dot keeps its own single red, so the cover cannot tint it.
  const pack = $derived(packStore.find(settings.pack));
  const lookStyle = $derived(pack ? pack.manifest.base : settings.style);
  // Accent

  const accents = [
    { value: "style", label: "Melo", hint: "The style's own colour" },
    { value: "cover", label: "From cover", hint: "A colour from the cover playing, made readable" },
    { value: "system", label: "System", hint: "The accent colour Windows uses" },
    { value: "custom", label: "Custom", hint: "A colour you pick" },
  ] as const;
  const accent = $derived(accentSource(settings));
  const accentHint = $derived(accents.find((a) => a.value === accent)?.hint ?? "");
  // Dot keeps its one red, and a theme can set its own colour.
  const accentLock = $derived(
    pack
      ? t("{name} sets its own accent", { name: pack.manifest.name })
      : lookStyle === "dot"
        ? t("Dot keeps its one red")
        : null,
  );
  let page = $state(pageColour());
  onMount(() => onThemeChange(() => (page = pageColour())));
  let coverColours = $state<string[]>([]);
  const coverArt = $derived(playerStore.state.track?.art ?? null);
  const coverWeb = $derived(playerStore.state.track?.art_url ?? null);
  $effect(() => {
    const cover = { art: coverArt, art_url: coverWeb };
    if (!cover.art && !cover.art_url) {
      coverColours = [];
      return;
    }
    let stale = false;
    void trackPalette(cover).then((c) => !stale && (coverColours = c));
    return () => (stale = true);
  });
  function chooseAccent(value: (typeof accents)[number]["value"]) {
    let custom = settings.accent_custom;
    if (value === "custom" && !custom) {
      // Starts from the colour on screen, so picking Custom changes nothing yet.
      const now = getComputedStyle(document.documentElement).getPropertyValue("--accent").trim();
      const rgb = parseCssColour(now);
      custom = rgb ? toHex(rgb) : MELO_DEFAULT;
    }
    onchange({ ...settings, accent_source: value, accent_custom: custom });
  }
  function commitAccent(hex: string) {
    onchange({ ...settings, accent_custom: hex, recent_colours: remember(settings.recent_colours, hex) });
  }

  let floating = $state<DesktopLyrics>({ ...DESKTOP_LYRICS });
  onMount(() => {
    void getDesktopLyrics()
      .then((l) => (floating = l))
      .catch(() => {});
    // Its own window and the tray change it too.
    const stop = onDesktopLyrics((l) => (floating = l));
    return () => void stop.then((s) => s());
  });
  function float(change: Partial<DesktopLyrics>) {
    changeDesktopLyrics(change)
      .then((l) => (floating = l))
      .catch(() => {});
  }

  let miniStyle = $state<MiniStyle>("bar");
  onMount(() => {
    void getMiniStyle().then((m) => (miniStyle = m)).catch(() => {});
  });
  function pickMini(next: MiniStyle) {
    const before = miniStyle;
    miniStyle = next;
    setMiniStyle(next).catch(() => (miniStyle = before));
  }

  // Font: the previews need every pair, which load from the app itself.
  let fontsReady = $state(false);
  $effect(() => {
    if (group === "appearance" && !fontsReady) void loadAllFonts().then(() => (fontsReady = true));
  });
  const fontSample = $derived(playerStore.state.track?.title ?? t("Good evening"));

  let packNote = $state<{ ok: boolean; lines: string[] } | null>(null);
  let packNoteEl = $state<HTMLElement | null>(null);
  async function installPack() {
    const result = await packStore.install();
    if (!result) return;
    packNote = result.ok
      ? { ok: true, lines: [t("Installed {name}").replace("{name}", result.name ?? "")] }
      : { ok: false, lines: result.errors.slice(0, 5) };
    // The dialog is small: bring the answer into view.
    await tick();
    packNoteEl?.scrollIntoView({ block: "nearest" });
  }
  let storeBusy = $state("");
  $effect(() => {
    if (group === "themes" && packStore.catalogState === "idle") void packStore.browse();
  });
  async function getFromStore(id: string) {
    storeBusy = id;
    const result = await packStore.installFromStore(id);
    storeBusy = "";
    packNote = result.ok
      ? { ok: true, lines: [t("Installed {name}").replace("{name}", result.name ?? "")] }
      : { ok: false, lines: result.errors.slice(0, 5) };
    await tick();
    packNoteEl?.scrollIntoView({ block: "nearest" });
  }
  async function removePack(id: string) {
    if (settings.pack === id) onchange({ ...settings, pack: "" });
    await packStore.remove(id);
    packNote = null;
  }
  const appearanceToggles = $derived<ToggleRow[]>([
    ...(lookStyle === "dot" && !pack
      ? [
          {
            key: "dot_monochrome" as const,
            label: "Monochrome",
            hint: "Show album art in black and white, and in colour when pointed at",
          },
        ]
      : []),
  ]);
  const playbackToggles: ToggleRow[] = [
    { key: "close_to_tray", label: "Close to tray", hint: "Keep playing when the window is closed" },
    {
      key: "remember_queue",
      label: "Remember the queue",
      hint: "Open Melo with the same songs, paused where you stopped. Turning this off deletes the saved queue",
    },
    {
      key: "similar_songs",
      label: "Keep playing similar songs",
      hint: "When your queue ends, carry on with songs like the last one. Sends that song to YouTube Music",
    },
    {
      key: "offline_mode",
      label: "Offline mode",
      hint: "Play only downloaded songs and your own files, and use no network",
    },
  ];
  const soundToggles: ToggleRow[] = [
    { key: "normalize_volume", label: "Normalize volume", hint: "Keep loudness even between tracks" },
    { key: "eq_enabled", label: "Equalizer", hint: "Shape the sound with ten bands, or pick a preset" },
  ];
  const privacyToggles: ToggleRow[] = [
    { key: "discord_presence", label: "Discord presence", hint: "Show what you're playing in Discord while it's open" },
    { key: "live_count", label: "Live listener count", hint: "Count this app in Melo's live total. Sends only a random id" },
    {
      key: "lyrics_netease",
      label: "Lyrics from NetEase Cloud Music",
      hint: "Look there for timed lyrics other sources don't have. Sends it the song's name and artist",
    },
    {
      key: "check_updates",
      label: "Look for updates",
      hint: "Check for a new version of Melo when it starts and every few hours",
    },
  ];

  const scrobbleToggles: ToggleRow[] = [
    { key: "scrobble_now_playing", label: "Show what's playing now", hint: "Tell the services about a song as it starts" },
    {
      key: "scrobble_primary_artist_only",
      label: "First artist only",
      hint: "Send only the first credited artist, for songs with several",
    },
  ];

  let updateState = $state<UpdateState | null>(null);
  let updateBusy = $state(false);
  let updateError = $state<string | null>(null);

  const inAppKeys: { keys: string; does: string }[] = [
    { keys: "Space", does: "Play or pause" },
    { keys: "/ or {ctrl} + F", does: "Search" },
    { keys: "{ctrl} + Shift + F", does: "Find in the list that is open" },
    { keys: "L", does: "Show or hide the lyrics" },
    { keys: "Q", does: "Show or hide the queue" },
    { keys: "F", does: "Like the song playing, or take the like away" },
    { keys: "{ctrl} + Z", does: "Undo what the note at the bottom says" },
    { keys: "Delete", does: "Take the chosen song out of your playlist" },
    { keys: "Alt + [ or Alt + ]", does: "Move this song's lyrics earlier or later" },
    { keys: "Alt + \\", does: "Mark a lyric line starting now" },
    { keys: "Esc", does: "Leave full screen" },
  ];
  const hotkeyActions: { action: HotkeyAction; label: string }[] = [
    { action: "play_pause", label: "Play or pause" },
    { action: "next", label: "Next song" },
    { action: "previous", label: "Previous song" },
    { action: "volume_up", label: "Volume up" },
    { action: "volume_down", label: "Volume down" },
    { action: "mini_player", label: "Mini-player" },
    { action: "desktop_lyrics", label: "Lock or unlock desktop lyrics" },
  ];
  const addonToggles: ToggleRow[] = [
    {
      key: "direct_source_stream",
      label: "Direct Source Stream",
      hint: "Play YouTube Music and Spotify songs from an add-on when one holds the same recording, often lossless",
    },
  ];
  const hotkeyToggle: ToggleRow[] = [
    {
      key: "global_hotkeys",
      label: "Hotkeys in other apps",
      hint: "Control Melo with the keys below while another app is in front",
    },
  ];
  let hotkeyTrouble = $state<Partial<Record<HotkeyAction, string>>>({});
  onMount(() => {
    const load = () => void hotkeyProblems().then((p) => (hotkeyTrouble = p)).catch(() => {});
    load();
    const unlisten = onHotkeysChanged(load);
    return () => void unlisten.then((u) => u());
  });

  function setHotkey(action: HotkeyAction, keys: string) {
    onchange({ ...settings, hotkeys: { ...settings.hotkeys, [action]: keys } });
  }

  let backupBusy = $state(false);
  let backupNote = $state<string | null>(null);
  let backupError = $state<string | null>(null);

  async function backup(restore: boolean) {
    backupBusy = true;
    backupNote = null;
    backupError = null;
    try {
      if (restore) {
        const restored = await backupImport();
        if (restored) {
          onchange(restored);
          backupNote = t("Backup restored.");
        }
      } else {
        const path = await backupExport();
        if (path) backupNote = t("Backup saved to {path}", { path });
      }
    } catch (e) {
      backupError = String(e);
    } finally {
      backupBusy = false;
    }
  }

  async function lookForUpdate() {
    updateBusy = true;
    updateError = null;
    try {
      updateState = await checkUpdate();
    } catch (e) {
      updateError = String(e);
    } finally {
      updateBusy = false;
    }
  }

  async function runUpdate() {
    updateBusy = true;
    try {
      await installUpdate();
    } catch (e) {
      updateError = String(e);
      updateBusy = false;
    }
  }

  const channels: { value: UpdateChannel; label: string }[] = [
    { value: "stable", label: "Stable" },
    { value: "beta", label: "Beta" },
  ];
  let betaCode = $state("");
  let betaNote = $state<string | null>(null);

  async function betaStep(run: () => Promise<void>) {
    updateBusy = true;
    updateError = null;
    betaNote = null;
    try {
      await run();
    } catch (e) {
      updateError = String(e);
    } finally {
      updateBusy = false;
    }
  }

  function joinTheBeta() {
    void betaStep(async () => {
      onchange(await joinBeta(betaCode));
      betaCode = "";
      beta = await betaStatus();
      betaNote = t("You're on the beta. Melo will offer each new beta as it comes out.");
      updateState = await checkUpdate();
    });
  }

  function chooseChannel(channel: UpdateChannel) {
    if (channel === settings.update_channel) return;
    void betaStep(async () => {
      onchange(await setUpdateChannel(channel));
      updateState = null;
    });
  }

  function goBackToStable() {
    void betaStep(async () => {
      const stable = await findStableToGoBack();
      if (stable) updateState = { configured: true, available: stable };
      else betaNote = t("No stable version is out yet. Melo will move to one when it comes out.");
    });
  }

  let accounts = $state<YouTubeAccount[] | null>(null);
  let accountBusy = $state(false);
  let accountError = $state<string | null>(null);

  async function accountStep(what: string, run: () => Promise<void>) {
    accountBusy = true;
    accountError = null;
    try {
      await run();
    } catch (e) {
      accountError = t("Could not {what}: {error}", { what: t(what), error: String(e) });
    } finally {
      accountBusy = false;
    }
  }

  const signIn = () => accountStep("open the sign-in window", youtubeSignIn);

  const signOut = () =>
    accountStep("sign out", async () => {
      await youtubeSignOut();
      accounts = null;
      await youtube.refreshSession();
    });

  const showAccounts = () =>
    accountStep("list your accounts", async () => {
      accounts = await youtubeAccounts();
    });

  const useAccount = (account: YouTubeAccount) =>
    accountStep("switch accounts", async () => {
      await youtubeUseAccount(account);
      accounts = null;
      await youtube.refreshSession();
    });

  let spotifyBusy = $state(false);
  let spotifyError = $state<string | null>(null);

  async function signOutOfSpotify() {
    spotifyBusy = true;
    spotifyError = null;
    try {
      await spotifySignOut();
      await spotify.refreshSession();
    } catch (e) {
      spotifyError = t("Could not sign out: {error}", { error: String(e) });
    } finally {
      spotifyBusy = false;
    }
  }

  // Search sends a row to point out: scroll to it, light it up for a moment, and put the
  // keyboard on its first control.
  let root: HTMLElement | undefined = $state();
  $effect(() => {
    const label = settingsDialog.target;
    if (!label || !root) return;
    const wanted = t(label).toLowerCase();
    let timer: ReturnType<typeof setTimeout> | undefined;
    void tick().then(() => {
      settingsDialog.target = null;
      const rows = [...root!.querySelectorAll<HTMLElement>(".card-row, h2.section-title")].filter(
        (el) => el.offsetParent !== null,
      );
      const row =
        rows.find((el) => el.querySelector("span, b")?.textContent?.trim().toLowerCase().startsWith(wanted)) ??
        rows.find((el) => el.textContent?.trim().toLowerCase().startsWith(wanted)) ??
        rows.find((el) => el.textContent?.toLowerCase().includes(wanted));
      if (!row) return;
      const box = row.matches("h2") ? ((row.nextElementSibling as HTMLElement | null) ?? row) : row;
      box.scrollIntoView({ block: "center", behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
      box.classList.add("found");
      timer = setTimeout(() => box.classList.remove("found"), 1800);
      (
        box.querySelector<HTMLElement>("[aria-checked='true']") ??
        box.querySelector<HTMLElement>("button, input, select, [tabindex='0']")
      )?.focus({ preventScroll: true });
    });
    return () => clearTimeout(timer);
  });

  function set<K extends keyof Settings>(key: K, value: Settings[K]) {
    onchange({ ...settings, [key]: value });
  }
</script>

{#snippet toggleRows(rows: ToggleRow[])}
  {#each rows as row (row.key)}
    <label class="card-row">
      <span>
        {t(row.label)}
        <small>{row.off ? t("Dot keeps its own single red") : t(row.hint)}</small>
      </span>
      <input
        type="checkbox"
        role="switch"
        disabled={row.off}
        checked={settings[row.key]}
        onchange={(e) => set(row.key, e.currentTarget.checked)}
      />
    </label>
  {/each}
{/snippet}

<!-- A group with one section already has its name as the dialog's title. -->
<section bind:this={root} class="settings screen-stack" class:solo={["appearance", "themes", "shortcuts", "about"].includes(group)}>
  <div hidden={group !== "appearance"}>
    <h2 class="section-title">{t("Appearance")}</h2>
    <div class="card-group">
      <div class="card-row">
        <span id="theme-label">{t("Theme")}</span>
        <div class="tab-strip" role="radiogroup" aria-labelledby="theme-label">
          {#each themes as theme (theme.value)}
            <button
              role="radio"
              aria-checked={settings.theme === theme.value}
              class:selected={settings.theme === theme.value}
              onclick={() => set("theme", theme.value)}>{t(theme.label)}</button
            >
          {/each}
        </div>
      </div>
      <div class="card-row">
        <span id="scale-label">
          {t("Interface size")}
          <small>{t("For this display. {ctrl}+plus and {ctrl}+minus change it anywhere", { ctrl })}</small>
        </span>
        <div class="tab-strip" role="radiogroup" aria-labelledby="scale-label">
          {#each SCALES as scale (scale)}
            <button
              role="radio"
              aria-checked={uiScale.percentFor(settings) === scale}
              class:selected={uiScale.percentFor(settings) === scale}
              onclick={() => onchange(uiScale.withPercent(settings, scale))}>{scale}%</button
            >
          {/each}
        </div>
      </div>
      <div class="card-row">
        <span id="motion-label">
          {t("Motion")}
          <small>{t(motionHint)}</small>
        </span>
        <div class="tab-strip" role="radiogroup" aria-labelledby="motion-label">
          {#each motions as m (m.value)}
            <button
              role="radio"
              aria-checked={settings.motion === m.value}
              class:selected={settings.motion === m.value}
              onclick={() => set("motion", m.value)}>{t(m.label)}</button
            >
          {/each}
        </div>
      </div>
      <div class="card-row">
        <span id="scene-label">
          {t("Song view")}
          <small>{t("What the full-screen song shows")}</small>
        </span>
        <div class="tab-strip" role="radiogroup" aria-labelledby="scene-label">
          {#each scenes as scene (scene.value)}
            <button
              role="radio"
              aria-checked={settings.scene === scene.value}
              class:selected={settings.scene === scene.value}
              onclick={() => set("scene", scene.value)}>{t(scene.label)}</button
            >
          {/each}
        </div>
      </div>
      <div class="card-row">
        <span id="backdrop-label">
          {t("Backdrop")}
          <small>{t(backdropHint)}</small>
        </span>
        <div class="tab-strip" role="radiogroup" aria-labelledby="backdrop-label">
          {#each backdrops as b (b.value)}
            <button
              role="radio"
              aria-checked={settings.backdrop === b.value}
              class:selected={settings.backdrop === b.value}
              onclick={() => set("backdrop", b.value)}>{t(b.label)}</button
            >
          {/each}
        </div>
      </div>
      <div class="card-row style-row">
        <span id="style-label">
          {t("Style")}
          <small>{t("Changes how Melo looks and feels, whatever the theme")}</small>
        </span>
        <div class="style-cards" role="radiogroup" aria-labelledby="style-label">
          {#each styles as style (style.id)}
            <button
              role="radio"
              aria-checked={!pack && settings.style === style.id}
              class="style-card"
              class:selected={!pack && settings.style === style.id}
              onclick={() => onchange({ ...settings, style: style.id, pack: "" })}
            >
              <StylePreview style={style.id} frosted={settings.glass_frosted} />
              <span class="style-name">{style.label}</span>
              <small>{t(style.hint)}</small>
            </button>
          {/each}
          {#each packStore.all as p (p.manifest.id)}
            <div class="pack-slot">
              <button
                role="radio"
                aria-checked={settings.pack === p.manifest.id}
                class="style-card"
                class:selected={settings.pack === p.manifest.id}
                onclick={() => set("pack", p.manifest.id)}
              >
                <StylePreview style={p.manifest.base} pack={p.manifest.id} />
                <span class="style-name">{p.manifest.name}</span>
                <small>{p.manifest.author.name}</small>
              </button>
              {#if packStore.isInstalled(p.manifest.id)}
                <button class="pack-remove" onclick={() => removePack(p.manifest.id)}>{t("Remove")}</button>
              {/if}
            </div>
          {/each}
        </div>
        <p class="store-note">{t("Find more themes, or install your own, in Themes.")}</p>
      </div>
      {#if !pack && settings.style === "liquid_glass"}
        <div class="card-row">
          <span id="glass-label">
            {t("Glass")}
            <small>{t("Liquid Glass lets the playing song's cover show through the bars and cards")}</small>
          </span>
          <div class="tab-strip" role="radiogroup" aria-labelledby="glass-label">
            {#each glassKinds as kind (kind.label)}
              <button
                role="radio"
                aria-checked={settings.glass_frosted === kind.frosted}
                class:selected={settings.glass_frosted === kind.frosted}
                onclick={() => set("glass_frosted", kind.frosted)}>{t(kind.label)}</button
              >
            {/each}
          </div>
        </div>
      {/if}
      <div class="card-row">
        <span id="accent-label">
          {t("Accent")}
          <small>{accentLock ?? t(accentHint)}</small>
        </span>
        <div class="tab-strip" role="radiogroup" aria-labelledby="accent-label">
          {#each accents as a (a.value)}
            <button
              role="radio"
              disabled={!!accentLock}
              aria-checked={accent === a.value}
              class:selected={accent === a.value}
              onclick={() => chooseAccent(a.value)}>{t(a.label)}</button
            >
          {/each}
        </div>
      </div>
      {#if accent === "custom" && !accentLock}
        <div class="card-row picker-row">
          <ColourPicker
            value={settings.accent_custom || MELO_DEFAULT}
            against={page}
            swatches={[
              { label: t("From this cover"), colours: coverColours },
              { label: t("Melo"), colours: MELO_SWATCHES },
              { label: t("Recent"), colours: settings.recent_colours },
            ]}
            onchange={(hex) => setAccent(hex)}
            oncommit={commitAccent}
          />
        </div>
      {/if}
      <div class="card-row">
        <span id="mini-label">
          {t("Mini-player style")}
          <small>{t("The small window that stays on top. Its own button changes this too")}</small>
        </span>
        <div class="tab-strip" role="radiogroup" aria-labelledby="mini-label">
          {#each MINI_STYLES as m (m.id)}
            <button
              role="radio"
              aria-checked={miniStyle === m.id}
              class:selected={miniStyle === m.id}
              onclick={() => pickMini(m.id)}>{t(m.label)}</button
            >
          {/each}
        </div>
      </div>
      <label class="card-row">
        <span>
          {t("Desktop lyrics")}
          <small>{t("The line being sung, floating over your other windows")}</small>
        </span>
        <input type="checkbox" role="switch" checked={floating.on} onchange={(e) => float({ on: e.currentTarget.checked })} />
      </label>
      {#if floating.on}
        <label class="card-row">
          <span>
            {t("Lock desktop lyrics")}
            <small>{t("Clicks go through to what is underneath. Unlock here, from the tray icon, or with its hotkey in Keyboard shortcuts")}</small>
          </span>
          <input type="checkbox" role="switch" checked={floating.locked} onchange={(e) => float({ locked: e.currentTarget.checked })} />
        </label>
        <label class="card-row">
          <span>{t("Desktop lyrics size")}</span>
          <span class="slider">
            <input
              type="range"
              min="60"
              max="200"
              step="10"
              value={floating.size}
              style:--fill="{((floating.size - 60) / 140) * 100}%"
              onchange={(e) => float({ size: Number(e.currentTarget.value) })}
            />
            <span class="value">{floating.size}%</span>
          </span>
        </label>
        <div class="card-row">
          <span id="float-colour-label">{t("Desktop lyrics colour")}</span>
          <div class="tab-strip" role="radiogroup" aria-labelledby="float-colour-label">
            <button role="radio" aria-checked={!floating.colour} onclick={() => float({ colour: "" })}>{t("From cover")}</button>
            <button
              role="radio"
              aria-checked={!!floating.colour}
              onclick={() => !floating.colour && float({ colour: desktopShades("", coverColours[0] ?? null).sung })}>{t("Custom")}</button
            >
          </div>
        </div>
        {#if floating.colour}
          <div class="card-row picker-row">
            <ColourPicker
              value={floating.colour}
              against={textOn(parseHex(floating.colour) ?? [255, 255, 255])}
              swatches={[
                { label: t("From this cover"), colours: coverColours },
                { label: t("Melo"), colours: MELO_SWATCHES },
              ]}
              use={(rgb) => toHex(rgb)}
              notes={{ poor: t("Faint against its outline"), adjusted: t("The outline round the words changes to suit it") }}
              onchange={() => {}}
              oncommit={(hex) => float({ colour: hex })}
            />
          </div>
        {/if}
      {/if}
      <div class="card-row style-row">
        <span>
          {t("Lyric colours")}
          <small>{t("They follow the cover and style, unless you pick your own. Melo keeps every one readable")}</small>
        </span>
        <LyricColours {settings} {coverColours} {onchange} />
      </div>
      <div class="card-row style-row">
        <span id="font-label">
          {t("Font")}
          <small>{t("A face for titles and one for text. Styles with a face of their own keep it for titles")}</small>
        </span>
        <div class="font-cards" role="radiogroup" aria-labelledby="font-label" aria-busy={!fontsReady}>
          {#each FONTS as f (f.id)}
            <button
              role="radio"
              aria-checked={settings.font === f.id}
              class="font-card"
              class:selected={settings.font === f.id}
              style:--card-display={f.display || MELO_FACE}
              style:--card-text={f.text || MELO_FACE}
              onclick={() => set("font", f.id)}
            >
              <span class="font-title">{fontSample}</span>
              <span class="font-text">{t(f.name)}</span>
            </button>
          {/each}
        </div>
      </div>
      <div class="card-row">
        <span>
          {t("Language")}
          <small>{t("The language of Melo's screens")}</small>
        </span>
        <Select
          value={settings.language ?? ""}
          options={languages.map((l) => ({ value: l.tag ?? "", label: l.tag ? l.name : t("System") }))}
          onchange={(v) => set("language", v || null)}
        />
      </div>
      {@render toggleRows(appearanceToggles)}
    </div>
  </div>

  <div hidden={group !== "themes"}>
    <h2 class="section-title">{t("Themes")}</h2>
    <div class="card-group">
      <div class="card-row style-row">
        <span>
          {t("More themes")}
          <small>{t("Made by people for Melo. A theme only changes how Melo looks.")}</small>
        </span>
        <div class="pack-install">
          <div class="pack-buttons">
            <button class="secondary" onclick={installPack}>{t("Install a theme from a folder")}</button>
          </div>
          {#if true}
            <div class="store" aria-busy={packStore.catalogState === "loading"}>
              {#if packStore.catalogState === "loading"}
                <p class="store-note">{t("Loading themes")}</p>
              {:else if packStore.catalogState === "failed"}
                <p class="store-note bad">{t("Could not reach the theme store, and there is no saved copy yet.")}</p>
              {:else}
                {#if packStore.catalogCached}
                  <p class="store-note">{t("You are offline. This is the list from the last time.")}</p>
                {/if}
                {#if packStore.catalogState === "ready" && packStore.offers.length === 0}
                  <p class="store-note">{t("There are no more themes in the store.")}</p>
                {/if}
                <div class="style-cards">
                  {#each packStore.offers as offer (offer.pack.manifest.id)}
                    <div class="pack-slot">
                      <div class="style-card store-card">
                        <StylePreview style={offer.pack.manifest.base} pack={offer.pack.manifest.id} />
                        <span class="style-name">{offer.pack.manifest.name}</span>
                        <small>{offer.pack.manifest.author.name}</small>
                        <small>{offer.pack.manifest.description}</small>
                      </div>
                      {#if offer.status === "installed"}
                        <span class="store-state">{t("Installed")}</span>
                      {:else}
                        <button
                          class="secondary"
                          disabled={storeBusy === offer.pack.manifest.id}
                          onclick={() => getFromStore(offer.pack.manifest.id)}
                        >
                          {offer.status === "update" ? t("Update") : t("Install")}
                        </button>
                      {/if}
                    </div>
                  {/each}
                </div>
              {/if}
            </div>
          {/if}
          {#if packNote}
            <ul class="pack-note" class:bad={!packNote.ok} role="status" bind:this={packNoteEl}>
              {#each packNote.lines as line}<li>{line}</li>{/each}
            </ul>
          {/if}
        </div>
      </div>
    </div>
  </div>

  <div hidden={group !== "accounts"}>
    <h2 class="section-title">{t("YouTube Music")}</h2>
    <div class="card-group">
      {#if youtube.session.signed_in}
        {@const account = youtube.session.account}
        <div class="card-row">
          <span class="account">
            {#if account?.photo}
              <img src={account.photo} alt="" referrerpolicy="no-referrer" />
            {/if}
            <span>
              {account?.name ?? t("Signed in")}
              {#if account?.handle}<small>{account.handle}</small>{/if}
            </span>
          </span>
          <span class="buttons">
            <button class="secondary" disabled={accountBusy} onclick={showAccounts}>{t("Switch account")}</button>
            <button class="secondary" disabled={accountBusy} onclick={signOut}>{t("Sign out")}</button>
          </span>
        </div>
        {#if accounts}
          {#each accounts as a (`${a.auth_user}:${a.page_id ?? ""}`)}
            <div class="card-row">
              <span class="account">
                {#if a.photo}<img src={a.photo} alt="" referrerpolicy="no-referrer" />{/if}
                <span>
                  {a.name}
                  {#if a.handle}<small>{a.handle}</small>{/if}
                </span>
              </span>
              {#if a.selected}
                <span class="quiet">{t("In use")}</span>
              {:else}
                <button class="secondary" disabled={accountBusy} onclick={() => useAccount(a)}>{t("Use")}</button>
              {/if}
            </div>
          {:else}
            <div class="card-row"><span class="quiet">{t("No other accounts on this sign-in.")}</span></div>
          {/each}
        {/if}
      {:else}
        <div class="card-row">
          <span>
            {t("Not signed in")}
            <small>{t("Sign in to see your library and your own picks on Home")}</small>
          </span>
          <button class="primary" disabled={accountBusy} onclick={signIn}>{t("Sign in")}</button>
        </div>
      {/if}
    </div>
    {#if accountError}<p class="error-box below" role="alert">{accountError}</p>{/if}
  </div>

  <div hidden={group !== "accounts"}>
    <h2 class="section-title">{t("Spotify")}</h2>
    <div class="card-group">
      {#if spotify.session.signed_in}
        <div class="card-row">
          <span>
            {spotify.session.display_name ?? spotify.session.username ?? t("Signed in")}
            <small>{t("Your liked songs and playlists are in the Library. Songs play from YouTube Music.")}</small>
          </span>
          <button class="secondary" disabled={spotifyBusy} onclick={signOutOfSpotify}>{t("Sign out")}</button>
        </div>
      {:else}
        <div class="card-row">
          <span>
            {t("Not signed in")}
            <small>{t("Spotify emails you a code. Melo never asks for your password.")}</small>
          </span>
        </div>
        <div class="card-row spotify-form">
          <SpotifySignInForm />
        </div>
      {/if}
    </div>
    {#if spotifyError}<p class="error-box below" role="alert">{spotifyError}</p>{/if}
  </div>

  <div hidden={group !== "accounts"}>
    <h2 class="section-title">{t("Add-ons")}</h2>
    <AddonSettings />
    <div class="card-group below">
      {@render toggleRows(addonToggles)}
      <label class="card-row">
        <span>
          {t("Length tolerance")}
          <small>{t("How far an add-on's copy may differ in length from the song and still count as it")}</small>
        </span>
        <span class="slider">
          <input
            type="range"
            min="1"
            max="15"
            step="1"
            value={settings.addon_tolerance_secs}
            style:--fill="{((settings.addon_tolerance_secs - 1) / 14) * 100}%"
            disabled={!settings.direct_source_stream}
            onchange={(e) => set("addon_tolerance_secs", Number(e.currentTarget.value))}
          />
          <span class="value">{settings.addon_tolerance_secs} s</span>
        </span>
      </label>
    </div>
  </div>

  <div hidden={group !== "playback"}>
    <h2 class="section-title">{t("Playback")}</h2>
    <div class="card-group">
      <div class="card-row">
        <span>
          {t("Streaming quality")}
          <small>{t(qualityHint)}</small>
        </span>
        <Select
          value={settings.stream_quality}
          options={qualities.map((q) => ({ value: q.value, label: t(q.label) }))}
          onchange={(v) => set("stream_quality", v as StreamQuality)}
        />
      </div>
      {@render toggleRows(playbackToggles)}
    </div>
  </div>

  <div hidden={group !== "playback"}>
    <h2 class="section-title">{t("Sound")}</h2>
    <div class="card-group">
      <label class="card-row">
        <span>
          {t("Crossfade")}
          <small>
            {settings.crossfade_secs === 0
              ? t("Off: songs follow each other with no gap")
              : t("Fade each song into the next. Songs from one album still run on with no gap")}
          </small>
        </span>
        <span class="slider">
          <input
            type="range"
            min="0"
            max="12"
            step="1"
            value={settings.crossfade_secs}
            style:--fill="{(settings.crossfade_secs / 12) * 100}%"
            aria-valuetext={settings.crossfade_secs === 0 ? t("Off") : t("{count} seconds", { count: settings.crossfade_secs })}
            onchange={(e) => set("crossfade_secs", Number(e.currentTarget.value))}
          />
          <span class="value">{settings.crossfade_secs === 0 ? t("Off") : `${settings.crossfade_secs} s`}</span>
        </span>
      </label>
      {@render toggleRows(soundToggles)}
      {#if settings.eq_enabled}
        <Equalizer {settings} onpreview={(next) => void previewSound(next)} {onchange} />
      {/if}
      {#if info?.bit_perfect}
        {@render toggleRows([
          {
            key: "bit_perfect",
            label: "Bit-perfect output",
            hint: "Send each song to your device untouched, at its own rate. Volume, the equalizer, crossfade and normalizing are off while it's on, and other apps can't play sound",
          },
        ])}
      {/if}
    </div>
  </div>

  <div hidden={group !== "accounts"}>
    <h2 class="section-title">{t("Scrobbling")}</h2>
    <div class="card-group">
      <ScrobbleAccounts />
      {@render toggleRows(scrobbleToggles)}
    </div>
  </div>

  <div hidden={group !== "accounts"}>
    <h2 class="section-title">{t("Melo Together")}</h2>
    <div class="card-group">
      <label class="card-row">
        <span>
          {t("Your name in rooms")}
          <small>{t("Left empty, others see this computer's name.")}</small>
        </span>
        <input
          type="text"
          maxlength="40"
          value={settings.together_name}
          onchange={(e) => set("together_name", e.currentTarget.value.trim())}
        />
      </label>
      <label class="card-row">
        <span>
          {t("Server")}
          <small>{t("Left empty, rooms go on Melo's own server. Phones and computers must use the same one.")}</small>
        </span>
        <input
          type="url"
          placeholder={t("https://melo-together.onrender.com")}
          value={settings.together_server}
          onchange={(e) => set("together_server", e.currentTarget.value.trim())}
        />
      </label>
    </div>
  </div>

  <div hidden={group !== "shortcuts"}>
    <h2 class="section-title">{t("Keyboard shortcuts")}</h2>
    <div class="card-group">
      {#each inAppKeys as k (k.keys)}
        <div class="card-row">
          <span>{t(k.does)}</span>
          <span class="value">{t(k.keys, { ctrl })}</span>
        </div>
      {/each}
    </div>
    <div class="card-group below">
      {@render toggleRows(hotkeyToggle)}
      {#each hotkeyActions as h (h.action)}
        <div class="card-row">
          <span>
            {t(h.label)}
            {#if settings.global_hotkeys && hotkeyTrouble[h.action]}
              <small class="trouble">{hotkeyTrouble[h.action]}</small>
            {/if}
          </span>
          <HotkeyField
            value={settings.hotkeys[h.action]}
            disabled={!settings.global_hotkeys}
            onchange={(keys) => setHotkey(h.action, keys)}
          />
        </div>
      {/each}
      <div class="card-row">
        <span>
          {t("Default keys")}
          <small>{t("Put every hotkey back the way Melo came")}</small>
        </span>
        <button
          class="secondary"
          disabled={!settings.global_hotkeys}
          onclick={() => onchange({ ...settings, hotkeys: { ...defaultHotkeys } })}>{t("Reset")}</button
        >
      </div>
    </div>
  </div>

  <div hidden={group !== "storage"}>
    <h2 class="section-title">{t("Backup")}</h2>
    <div class="card-group">
      <div class="card-row">
        <span>
          {t("Back up")}
          <small>{t("Save your settings and equalizer to a file that Melo for Android can restore too")}</small>
        </span>
        <button class="secondary" disabled={backupBusy} onclick={() => backup(false)}>{t("Back up")}</button>
      </div>
      <div class="card-row">
        <span>
          {t("Restore")}
          <small>{t("Use a backup from this computer or from Melo for Android. Accounts aren't in backups")}</small>
        </span>
        <button class="secondary" disabled={backupBusy} onclick={() => backup(true)}>{t("Restore")}</button>
      </div>
    </div>
    {#if backupNote}<p class="notice-box below" role="status">{backupNote}</p>{/if}
    {#if backupError}<p class="error-box below" role="alert">{backupError}</p>{/if}
  </div>

  <div hidden={group !== "storage"}>
    <h2 class="section-title">{t("Sharing and updates")}</h2>
    <div class="card-group">
      {@render toggleRows(privacyToggles)}
    </div>
  </div>

  <div hidden={group !== "about"}>
    <h2 class="section-title">{t("About")}</h2>
    <div class="card-group">
      {#if info}
        <div class="card-row">
          <span>{t("Version")}</span>
          <span class="value"
            >{info.version}{#if beta?.prerelease}<span class="beta-tag">{t("Beta")}</span>{/if}</span
          >
        </div>
      {/if}
      {#if beta?.offered && !beta.joined}
        <div class="card-row">
          <span>
            {t("Join the private beta")}
            <small>{t("Get test versions of Melo before they're released. Enter the code you were given in the Melo Discord")}</small>
          </span>
          <form
            class="beta-join"
            onsubmit={(e) => {
              e.preventDefault();
              joinTheBeta();
            }}
          >
            <input
              type="text"
              placeholder={t("Beta code")}
              aria-label={t("Beta code")}
              autocomplete="off"
              spellcheck="false"
              bind:value={betaCode}
            />
            <button class="primary" type="submit" disabled={updateBusy || !betaCode.trim()}>{t("Join")}</button>
          </form>
        </div>
      {/if}
      {#if beta?.offered && beta.joined}
        <div class="card-row">
          <span id="channel-label">
            {t("Updates from")}
            <small>
              {#if settings.update_channel === "beta"}
                {t("Each beta as it comes out, and stable versions once they're newer")}
              {:else}
                {t("Released versions only. You can switch back to Beta without a new code")}
              {/if}
            </small>
          </span>
          <div class="tab-strip" role="radiogroup" aria-labelledby="channel-label">
            {#each channels as channel (channel.value)}
              <button
                role="radio"
                aria-checked={settings.update_channel === channel.value}
                class:selected={settings.update_channel === channel.value}
                disabled={updateBusy}
                onclick={() => chooseChannel(channel.value)}>{t(channel.label)}</button
              >
            {/each}
          </div>
        </div>
      {/if}
      {#if beta?.prerelease && settings.update_channel === "stable" && !updateState?.available}
        <div class="card-row">
          <span>
            {t("Go back to the stable version now")}
            <small>{t("Install the newest stable version, even though it's older than this beta")}</small>
          </span>
          <button class="secondary" disabled={updateBusy} onclick={goBackToStable}>{t("Go back")}</button>
        </div>
      {/if}
      <div class="card-row">
        <span>
          {t("Updates")}
          <small>
            {#if updateState && !updateState.configured}
              {t("This build can't update itself. Get new versions from the releases page.")}
            {:else if updateState?.available}
              {t("Melo {version} is ready to install.", { version: updateState.available.version })}
            {:else if updateState}
              {t("Melo is up to date.")}
            {:else}
              {t("See whether a newer Melo is out.")}
            {/if}
          </small>
        </span>
        {#if updateState?.available}
          <button class="primary" disabled={updateBusy} onclick={runUpdate}>{t("Install and restart")}</button>
        {:else}
          <button class="secondary" disabled={updateBusy} onclick={lookForUpdate}>{t("Check for updates")}</button>
        {/if}
      </div>
      <div class="card-row">
        <span>
          {t("Logs")}
          <small>{t("Save Melo's logs and any crash reports to send with a bug report")}</small>
        </span>
        <button class="secondary" onclick={onexportlogs}>{t("Export logs")}</button>
      </div>
      {#if info}
        <div class="card-row">
          <span>{t("Data folder")}</span>
          <code class="value">{info.data_dir}</code>
        </div>
        <div class="card-row">
          <span>{t("Database schema")}</span>
          <span class="value">{info.schema_version}</span>
        </div>
      {/if}
    </div>
    {#if betaNote}<p class="notice-box below" role="status">{betaNote}</p>{/if}
    {#if updateError}<p class="error-box below" role="alert">{updateError}</p>{/if}
  </div>
</section>

<style>
  /* A row Settings search led to: a ring that fades out. */
  .settings :global(.found) {
    animation: found 1.8s var(--ease-standard);
  }

  @keyframes found {
    0%,
    40% {
      outline: calc(var(--border-width) * 2) solid var(--accent);
      outline-offset: -2px;
      background: color-mix(in srgb, var(--accent) 12%, transparent);
    }
  }

  .beta-tag {
    margin-left: 8px;
    padding: 1px 8px;
    border-radius: var(--radius-pill);
    background: var(--selected-bg);
    color: var(--on-selected);
    font-size: 0.75rem;
    font-weight: 600;
  }

  .beta-join {
    display: flex;
    gap: 8px;
  }

  .beta-join input {
    width: 12rem;
  }

  .trouble {
    color: var(--danger);
  }

  .solo .section-title {
    display: none;
  }

  .settings {
    max-width: 720px;
  }

  .account {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    min-width: 0;
  }

  .account img {
    width: 36px;
    height: 36px;
    border-radius: var(--radius-round);
    object-fit: cover;
  }

  .buttons {
    display: flex;
    gap: var(--space-2);
  }

  .spotify-form {
    flex-direction: column;
    align-items: stretch;
    gap: var(--space-2);
  }

  .spotify-form :global(.sign-in) {
    justify-content: flex-start;
  }

  .slider {
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }

  .slider input {
    width: 180px;
  }

  .slider .value {
    min-width: 3ch;
    font-variant-numeric: tabular-nums;
  }

  .below {
    margin-top: var(--space-2);
  }

  .value {
    color: var(--text-secondary);
    text-align: right;
    overflow-wrap: anywhere;
  }

  code {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
  }

  .font-cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(9.5rem, 1fr));
    gap: var(--space-2);
  }

  .font-card {
    display: grid;
    gap: var(--space-1);
    text-align: start;
    padding: var(--space-3);
    border-radius: var(--radius-md);
    border: var(--border-width) solid var(--border);
    background: var(--surface-2);
    color: var(--text-primary);
    min-width: 0;
  }

  .font-card:hover {
    background: var(--surface-3);
  }

  .font-card.selected {
    border-color: var(--accent);
    background: var(--surface-3);
  }

  .font-title {
    font-family: var(--card-display);
    font-size: var(--text-lg);
    font-weight: 650;
    font-synthesis-weight: none;
    line-height: 1.2;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .font-text {
    font-family: var(--card-text);
    font-size: var(--text-sm);
    color: var(--text-secondary);
  }

  .picker-row {
    display: block;
    padding-block: var(--space-4);
  }

  /* The label on top and the cards under it, so any number of styles fit in a row. */
  .style-row {
    flex-direction: column;
    align-items: stretch;
    gap: var(--space-3);
  }

  .style-cards {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
    justify-content: flex-start;
  }

  .style-card {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    width: 150px;
    padding: var(--space-2);
    border: var(--border-width) solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--surface-2);
    color: var(--text-primary);
    text-align: left;
    cursor: pointer;
    transition: border-color var(--duration-fast) var(--ease-standard);
  }

  .style-card:hover {
    border-color: var(--text-muted);
  }

  .style-card.selected {
    border-color: var(--accent);
    /* A second ring, so the choice shows without relying on colour alone. */
    outline: 2px solid var(--accent); /* token-ok: the selection ring */
    outline-offset: -1px;
  }

  .style-name {
    font-weight: var(--weight-medium);
  }

  .pack-slot {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    width: 150px;
  }

  .pack-slot .style-card {
    width: 100%;
  }

  .pack-remove {
    align-self: flex-start;
    padding: 0 var(--space-1);
    border: 0;
    background: none;
    color: var(--text-secondary);
    font-size: var(--text-sm);
    cursor: pointer;
    text-decoration: underline;
  }

  .pack-install {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--space-2);
  }

  .pack-buttons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .store {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .store-note {
    margin: 0;
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .store-note.bad {
    color: var(--danger);
  }

  .store-card {
    cursor: default;
    text-align: left;
  }

  .store-state {
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .pack-note {
    margin: 0;
    padding-left: var(--space-4);
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .pack-note.bad {
    color: var(--danger);
  }
</style>
