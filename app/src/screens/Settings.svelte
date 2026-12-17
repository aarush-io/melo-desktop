<script lang="ts">
  import { onMount } from "svelte";
  import {
    getAppInfo,
    youtubeAccounts,
    youtubeSignIn,
    youtubeSignOut,
    youtubeUseAccount,
  } from "../lib/api";
  import { youtube } from "../lib/youtube.svelte";
  import type { AppInfo, Settings, StreamQuality, Theme, YouTubeAccount } from "../lib/types";

  let { settings, onchange }: { settings: Settings; onchange: (next: Settings) => void } =
    $props();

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

  const qualities: { value: StreamQuality; label: string }[] = [
    { value: "low", label: "Low" },
    { value: "normal", label: "Normal" },
    { value: "high", label: "High" },
  ];

  type Toggle = "colour_from_cover" | "normalize_volume" | "close_to_tray" | "discord_presence";
  const toggles: { key: Toggle; label: string; hint: string }[] = [
    { key: "colour_from_cover", label: "Colour from the cover", hint: "Tint the player with the album art" },
    { key: "normalize_volume", label: "Normalize volume", hint: "Keep loudness even between tracks" },
    { key: "close_to_tray", label: "Close to tray", hint: "Keep playing when the window is closed" },
    { key: "discord_presence", label: "Discord presence", hint: "Show what you're playing in Discord" },
  ];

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

  function set<K extends keyof Settings>(key: K, value: Settings[K]) {
    onchange({ ...settings, [key]: value });
  }
</script>

<section class="settings">
  <h1>Settings</h1>

  <h2>Appearance</h2>
  <div class="group">
    <div class="row">
      <span id="theme-label">Theme</span>
      <div class="segmented" role="radiogroup" aria-labelledby="theme-label">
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
  </div>

  <h2>YouTube Music</h2>
  <div class="group">
    {#if youtube.session.signed_in}
      {@const account = youtube.session.account}
      <div class="row">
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
          <div class="row">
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
          <div class="row"><span class="quiet">No other accounts on this sign-in.</span></div>
        {/each}
      {/if}
    {:else}
      <div class="row">
        <span>
          Not signed in
          <small>Sign in to see your library and your own picks on Home</small>
        </span>
        <button class="primary" disabled={accountBusy} onclick={signIn}>Sign in</button>
      </div>
    {/if}
  </div>
  {#if accountError}<p class="error-box" role="alert">{accountError}</p>{/if}

  <h2>Playback</h2>
  <div class="group">
    <label class="row">
      <span>Streaming quality</span>
      <select
        value={settings.stream_quality}
        onchange={(e) => set("stream_quality", e.currentTarget.value as StreamQuality)}
      >
        {#each qualities as q (q.value)}
          <option value={q.value}>{q.label}</option>
        {/each}
      </select>
    </label>
    {#each toggles as t (t.key)}
      <label class="row">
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
  </div>

  {#if info}
    <h2>About</h2>
    <dl class="group about">
      <dt>Version</dt>
      <dd>{info.version}</dd>
      <dt>Database schema</dt>
      <dd>{info.schema_version}</dd>
      <dt>Data folder</dt>
      <dd><code>{info.data_dir}</code></dd>
      <dt>Logs</dt>
      <dd><code>{info.log_dir}</code></dd>
    </dl>
  {/if}
</section>

<style>
  .settings {
    max-width: 720px;
  }

  h1 {
    font-size: var(--text-2xl);
    margin-bottom: var(--space-5);
  }

  h2 {
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    color: var(--text-secondary);
    text-transform: uppercase;
    letter-spacing: 0.06em;
    margin: var(--space-5) 0 var(--space-2);
  }

  .group {
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    overflow: hidden;
    margin: 0;
  }

  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-4);
    padding: var(--space-3) var(--space-4);
    border-bottom: 1px solid var(--border);
  }

  .row:last-child {
    border-bottom: none;
  }

  small {
    display: block;
    color: var(--text-muted);
    font-size: var(--text-xs);
  }

  select {
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    padding: var(--space-1) var(--space-2);
  }

  input[type="checkbox"] {
    accent-color: var(--accent);
    width: 18px;
    height: 18px;
  }

  .segmented {
    display: inline-flex;
    background: var(--surface-2);
    border-radius: var(--radius-pill);
    padding: 2px;
  }

  .segmented button {
    border: none;
    background: transparent;
    padding: var(--space-1) var(--space-3);
    border-radius: var(--radius-pill);
    cursor: pointer;
    color: var(--text-secondary);
  }

  .segmented button.selected {
    background: var(--accent);
    color: var(--on-accent);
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

  .error-box {
    margin-top: var(--space-2);
  }

  .about {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: var(--space-2) var(--space-4);
    padding: var(--space-4);
  }

  dt {
    color: var(--text-secondary);
  }

  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }

  code {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
  }
</style>
