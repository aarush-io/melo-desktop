<script lang="ts">
  import { onMount } from "svelte";
  import {
    backupExport,
    backupImport,
    checkUpdate,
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
    Settings,
    StreamQuality,
    SurfaceStyle,
    Theme,
    UpdateState,
    YouTubeAccount,
  } from "../lib/types";

  let {
    settings,
    onchange,
    onexportlogs,
  }: {
    settings: Settings;
    onchange: (next: Settings) => void;
    /** Saves the logs for a bug report. */
    onexportlogs: () => void;
  } = $props();

  let info = $state<AppInfo | null>(null);

  onMount(async () => {
    info = await getAppInfo().catch(() => null);
  });

  const themes: { value: Theme; label: string }[] = [
    { value: "system", label: "System" },
    { value: "light", label: "Light" },
    { value: "dark", label: "Dark" },
    { value: "black", label: "Black" },
  ];

  const looks: { value: SurfaceStyle; label: string }[] = [
    { value: "solid", label: "Solid" },
    { value: "glass", label: "Glass" },
    { value: "frost", label: "Frost" },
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
    | "colour_from_cover"
    | "normalize_volume"
    | "eq_enabled"
    | "bit_perfect"
    | "close_to_tray"
    | "discord_presence"
    | "live_count"
    | "check_updates"
    | "scrobble_now_playing"
    | "scrobble_primary_artist_only"
    | "offline_mode"
    | "direct_source_stream"
    | "global_hotkeys";
  type ToggleRow = { key: Toggle; label: string; hint: string };
  const appearanceToggles: ToggleRow[] = [
    { key: "colour_from_cover", label: "Colour from the cover", hint: "Tint Melo with the colour of the album art playing" },
  ];
  const playbackToggles: ToggleRow[] = [
    { key: "close_to_tray", label: "Close to tray", hint: "Keep playing when the window is closed" },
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
    { key: "check_updates", label: "Look for updates", hint: "Check for a new version of Melo when it starts" },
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
    { keys: `/ or ${ctrl} + F`, does: "Search" },
    { keys: "L", does: "Show or hide the lyrics" },
    { keys: "Q", does: "Show or hide the queue" },
    { keys: "Esc", does: "Leave full screen" },
  ];
  const hotkeyActions: { action: HotkeyAction; label: string }[] = [
    { action: "play_pause", label: "Play or pause" },
    { action: "next", label: "Next song" },
    { action: "previous", label: "Previous song" },
    { action: "volume_up", label: "Volume up" },
    { action: "volume_down", label: "Volume down" },
    { action: "mini_player", label: "Mini-player" },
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
          backupNote = "Backup restored.";
        }
      } else {
        const path = await backupExport();
        if (path) backupNote = `Backup saved to ${path}`;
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

  let accounts = $state<YouTubeAccount[] | null>(null);
  let accountBusy = $state(false);
  let accountError = $state<string | null>(null);

  async function accountStep(what: string, run: () => Promise<void>) {
    accountBusy = true;
    accountError = null;
    try {
      await run();
    } catch (e) {
      accountError = `Could not ${what}: ${String(e)}`;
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
      spotifyError = `Could not sign out: ${String(e)}`;
    } finally {
      spotifyBusy = false;
    }
  }

  function set<K extends keyof Settings>(key: K, value: Settings[K]) {
    onchange({ ...settings, [key]: value });
  }
</script>

{#snippet toggleRows(rows: ToggleRow[])}
  {#each rows as t (t.key)}
    <label class="card-row">
      <span>
        {t.label}
        <small>{t.hint}</small>
      </span>
      <input
        type="checkbox"
        role="switch"
        checked={settings[t.key]}
        onchange={(e) => set(t.key, e.currentTarget.checked)}
      />
    </label>
  {/each}
{/snippet}

<section class="settings screen-stack">
  <header class="screen-head"><h1>Settings</h1></header>

  <div>
    <h2 class="section-title">Appearance</h2>
    <div class="card-group">
      <div class="card-row">
        <span id="theme-label">Theme</span>
        <div class="tab-strip" role="radiogroup" aria-labelledby="theme-label">
          {#each themes as theme (theme.value)}
            <button
              role="radio"
              aria-checked={settings.theme === theme.value}
              class:selected={settings.theme === theme.value}
              onclick={() => set("theme", theme.value)}>{theme.label}</button
            >
          {/each}
        </div>
      </div>
      <div class="card-row">
        <span id="look-label">
          Look
          <small>Glass and Frost let the playing song's cover show through the bars and cards</small>
        </span>
        <div class="tab-strip" role="radiogroup" aria-labelledby="look-label">
          {#each looks as look (look.value)}
            <button
              role="radio"
              aria-checked={settings.surface_style === look.value}
              class:selected={settings.surface_style === look.value}
              onclick={() => set("surface_style", look.value)}>{look.label}</button
            >
          {/each}
        </div>
      </div>
      {@render toggleRows(appearanceToggles)}
    </div>
  </div>

  <div>
    <h2 class="section-title">YouTube Music</h2>
    <div class="card-group">
      {#if youtube.session.signed_in}
        {@const account = youtube.session.account}
        <div class="card-row">
          <span class="account">
            {#if account?.photo}
              <img src={account.photo} alt="" referrerpolicy="no-referrer" />
            {/if}
            <span>
              {account?.name ?? "Signed in"}
              {#if account?.handle}<small>{account.handle}</small>{/if}
            </span>
          </span>
          <span class="buttons">
            <button class="secondary" disabled={accountBusy} onclick={showAccounts}>Switch account</button>
            <button class="secondary" disabled={accountBusy} onclick={signOut}>Sign out</button>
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
                <span class="quiet">In use</span>
              {:else}
                <button class="secondary" disabled={accountBusy} onclick={() => useAccount(a)}>Use</button>
              {/if}
            </div>
          {:else}
            <div class="card-row"><span class="quiet">No other accounts on this sign-in.</span></div>
          {/each}
        {/if}
      {:else}
        <div class="card-row">
          <span>
            Not signed in
            <small>Sign in to see your library and your own picks on Home</small>
          </span>
          <button class="primary" disabled={accountBusy} onclick={signIn}>Sign in</button>
        </div>
      {/if}
    </div>
    {#if accountError}<p class="error-box below" role="alert">{accountError}</p>{/if}
  </div>

  <div>
    <h2 class="section-title">Spotify</h2>
    <div class="card-group">
      {#if spotify.session.signed_in}
        <div class="card-row">
          <span>
            {spotify.session.display_name ?? spotify.session.username ?? "Signed in"}
            <small>Your liked songs and playlists are in the Library. Songs play from YouTube Music.</small>
          </span>
          <button class="secondary" disabled={spotifyBusy} onclick={signOutOfSpotify}>Sign out</button>
        </div>
      {:else}
        <div class="card-row">
          <span>
            Not signed in
            <small>Spotify emails you a code. Melo never asks for your password.</small>
          </span>
        </div>
        <div class="card-row spotify-form">
          <SpotifySignInForm />
        </div>
      {/if}
    </div>
    {#if spotifyError}<p class="error-box below" role="alert">{spotifyError}</p>{/if}
  </div>

  <div>
    <h2 class="section-title">Add-ons</h2>
    <AddonSettings />
    <div class="card-group below">
      {@render toggleRows(addonToggles)}
      <label class="card-row">
        <span>
          Length tolerance
          <small>How far an add-on's copy may differ in length from the song and still count as it</small>
        </span>
        <span class="slider">
          <input
            type="range"
            min="1"
            max="15"
            step="1"
            value={settings.addon_tolerance_secs}
            disabled={!settings.direct_source_stream}
            onchange={(e) => set("addon_tolerance_secs", Number(e.currentTarget.value))}
          />
          <span class="value">{settings.addon_tolerance_secs} s</span>
        </span>
      </label>
    </div>
  </div>

  <div>
    <h2 class="section-title">Playback</h2>
    <div class="card-group">
      <label class="card-row">
        <span>
          Streaming quality
          <small>{qualityHint}</small>
        </span>
        <select
          value={settings.stream_quality}
          onchange={(e) => set("stream_quality", e.currentTarget.value as StreamQuality)}
        >
          {#each qualities as q (q.value)}
            <option value={q.value}>{q.label}</option>
          {/each}
        </select>
      </label>
      {@render toggleRows(playbackToggles)}
    </div>
  </div>

  <div>
    <h2 class="section-title">Sound</h2>
    <div class="card-group">
      <label class="card-row">
        <span>
          Crossfade
          <small>
            {settings.crossfade_secs === 0
              ? "Off: songs follow each other with no gap"
              : "Fade each song into the next. Songs from one album still run on with no gap"}
          </small>
        </span>
        <span class="slider">
          <input
            type="range"
            min="0"
            max="12"
            step="1"
            value={settings.crossfade_secs}
            aria-valuetext={settings.crossfade_secs === 0 ? "Off" : `${settings.crossfade_secs} seconds`}
            onchange={(e) => set("crossfade_secs", Number(e.currentTarget.value))}
          />
          <span class="value">{settings.crossfade_secs === 0 ? "Off" : `${settings.crossfade_secs} s`}</span>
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

  <div>
    <h2 class="section-title">Scrobbling</h2>
    <div class="card-group">
      <ScrobbleAccounts />
      {@render toggleRows(scrobbleToggles)}
    </div>
  </div>

  <div>
    <h2 class="section-title">Melo Together</h2>
    <div class="card-group">
      <label class="card-row">
        <span>
          Your name in rooms
          <small>Left empty, others see this computer's name.</small>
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
          Server
          <small>Left empty, rooms go on Melo's own server. Phones and computers must use the same one.</small>
        </span>
        <input
          type="url"
          placeholder="https://melo-together.onrender.com"
          value={settings.together_server}
          onchange={(e) => set("together_server", e.currentTarget.value.trim())}
        />
      </label>
    </div>
  </div>

  <div>
    <h2 class="section-title">Keyboard shortcuts</h2>
    <div class="card-group">
      {#each inAppKeys as k (k.keys)}
        <div class="card-row">
          <span>{k.does}</span>
          <span class="value">{k.keys}</span>
        </div>
      {/each}
    </div>
    <div class="card-group below">
      {@render toggleRows(hotkeyToggle)}
      {#each hotkeyActions as h (h.action)}
        <div class="card-row">
          <span>
            {h.label}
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
          Default keys
          <small>Put every hotkey back the way Melo came</small>
        </span>
        <button
          class="secondary"
          disabled={!settings.global_hotkeys}
          onclick={() => onchange({ ...settings, hotkeys: { ...defaultHotkeys } })}>Reset</button
        >
      </div>
    </div>
  </div>

  <div>
    <h2 class="section-title">Backup</h2>
    <div class="card-group">
      <div class="card-row">
        <span>
          Back up
          <small>Save your settings and equalizer to a file that Melo for Android can restore too</small>
        </span>
        <button class="secondary" disabled={backupBusy} onclick={() => backup(false)}>Back up</button>
      </div>
      <div class="card-row">
        <span>
          Restore
          <small>Use a backup from this computer or from Melo for Android. Accounts aren't in backups</small>
        </span>
        <button class="secondary" disabled={backupBusy} onclick={() => backup(true)}>Restore</button>
      </div>
    </div>
    {#if backupNote}<p class="notice-box below" role="status">{backupNote}</p>{/if}
    {#if backupError}<p class="error-box below" role="alert">{backupError}</p>{/if}
  </div>

  <div>
    <h2 class="section-title">Sharing and updates</h2>
    <div class="card-group">
      {@render toggleRows(privacyToggles)}
    </div>
  </div>

  <div>
    <h2 class="section-title">About</h2>
    <div class="card-group">
      {#if info}
        <div class="card-row">
          <span>Version</span>
          <span class="value">{info.version}</span>
        </div>
      {/if}
      <div class="card-row">
        <span>
          Updates
          <small>
            {#if updateState && !updateState.configured}
              This build can't update itself. Get new versions from the releases page.
            {:else if updateState?.available}
              Melo {updateState.available.version} is ready to install.
            {:else if updateState}
              Melo is up to date.
            {:else}
              See whether a newer Melo is out.
            {/if}
          </small>
        </span>
        {#if updateState?.available}
          <button class="primary" disabled={updateBusy} onclick={runUpdate}>Install and restart</button>
        {:else}
          <button class="secondary" disabled={updateBusy} onclick={lookForUpdate}>Check for updates</button>
        {/if}
      </div>
      <div class="card-row">
        <span>
          Logs
          <small>Save Melo's logs and any crash reports to send with a bug report</small>
        </span>
        <button class="secondary" onclick={onexportlogs}>Export logs</button>
      </div>
      {#if info}
        <div class="card-row">
          <span>Data folder</span>
          <code class="value">{info.data_dir}</code>
        </div>
        <div class="card-row">
          <span>Database schema</span>
          <span class="value">{info.schema_version}</span>
        </div>
      {/if}
    </div>
    {#if updateError}<p class="error-box below" role="alert">{updateError}</p>{/if}
  </div>
</section>

<style>
  .trouble {
    color: var(--danger);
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
    border-radius: 50%;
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
    accent-color: var(--accent);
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
</style>
