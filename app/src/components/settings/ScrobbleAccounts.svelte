<script lang="ts">
  import { onMount } from "svelte";
  import {
    onScrobbleAccounts,
    onScrobbleError,
    scrobbleAccounts,
    scrobbleListenBrainz,
    scrobbleServices,
    scrobbleSetEnabled,
    scrobbleSignOut,
    scrobbleWebSignIn,
  } from "../../lib/api";
  import type { ScrobbleAccount, ScrobbleService, ScrobbleServiceInfo } from "../../lib/types";

  let services = $state<ScrobbleServiceInfo[]>([]);
  let accounts = $state<ScrobbleAccount[]>([]);
  let busy = $state<ScrobbleService | null>(null);
  let waiting = $state<ScrobbleService | null>(null);
  let error = $state<string | null>(null);
  let token = $state("");
  /** A key pasted for a service this build has none for. */
  let keys = $state<Record<string, { key: string; secret: string }>>({});

  async function load() {
    try {
      accounts = await scrobbleAccounts();
      if (waiting && accounts.some((a) => a.service === waiting)) waiting = null;
    } catch (e) {
      error = `Could not load your scrobbling accounts: ${String(e)}`;
    }
  }

  onMount(() => {
    scrobbleServices()
      .then((s) => {
        services = s;
        for (const x of s) keys[x.service] = { key: "", secret: "" };
      })
      .catch(() => {});
    void load();
    const offs = Promise.all([
      onScrobbleAccounts(() => void load()),
      onScrobbleError((m) => {
        waiting = null;
        error = `Could not connect: ${m}`;
      }),
    ]);
    return () => void offs.then((o) => o.forEach((f) => f()));
  });

  async function step(service: ScrobbleService, what: string, work: () => Promise<unknown>) {
    busy = service;
    error = null;
    try {
      await work();
    } catch (e) {
      error = `Could not ${what}: ${String(e)}`;
    } finally {
      busy = null;
    }
  }

  const connectWeb = (s: ScrobbleServiceInfo) =>
    step(s.service, `open ${s.label}`, async () => {
      const pasted = keys[s.service];
      await scrobbleWebSignIn(
        s.service,
        s.has_key ? null : pasted?.key || null,
        s.has_key ? null : pasted?.secret || null,
      );
      waiting = s.service;
    });

  const connectToken = (s: ScrobbleServiceInfo) =>
    step(s.service, "connect ListenBrainz", async () => {
      await scrobbleListenBrainz(token);
      token = "";
      await load();
    });

  const account = (s: ScrobbleService) => accounts.find((a) => a.service === s) ?? null;
</script>

{#each services as s (s.service)}
  {@const a = account(s.service)}
  {#if a}
    <div class="card-row">
      <span>
        {s.label}
        <small>
          {a.username || "Connected"}{a.pending > 0 ? ` · ${a.pending} waiting to send` : ""}
        </small>
      </span>
      <span class="buttons">
        <input
          type="checkbox"
          aria-label={`Send listens to ${s.label}`}
          checked={a.enabled}
          onchange={(e) => scrobbleSetEnabled(s.service, e.currentTarget.checked)}
        />
        <button class="secondary" disabled={busy !== null} onclick={() => step(s.service, "sign out", () => scrobbleSignOut(s.service))}
          >Sign out</button
        >
      </span>
    </div>
  {:else if s.web_sign_in}
    <div class="card-row">
      <span>
        {s.label}
        <small>
          {waiting === s.service
            ? `Allow Melo on the ${s.label} page that opened. This updates on its own.`
            : `You approve Melo on ${s.label}'s own website. Melo never sees your password.`}
        </small>
      </span>
      <button
        class="secondary"
        disabled={busy !== null || (!s.has_key && !(keys[s.service]?.key && keys[s.service]?.secret))}
        onclick={() => connectWeb(s)}>Connect</button
      >
    </div>
    {#if !s.has_key && keys[s.service]}
      {@const pasted = keys[s.service]!}
      <div class="card-row">
        <span>API key <small>This build has no {s.label} key. Make one on {s.label}'s API page.</small></span>
        <span class="buttons">
          <input type="text" placeholder="Key" bind:value={pasted.key} />
          <input type="password" placeholder="Secret" bind:value={pasted.secret} />
        </span>
      </div>
    {/if}
  {:else}
    <div class="card-row">
      <span>
        {s.label}
        <small>Paste the user token from listenbrainz.org/settings.</small>
      </span>
      <span class="buttons">
        <input type="password" placeholder="User token" autocomplete="off" bind:value={token} />
        <button class="secondary" disabled={busy !== null || !token.trim()} onclick={() => connectToken(s)}>Connect</button>
      </span>
    </div>
  {/if}
{/each}
{#if error}
  <div class="card-row"><span class="error-text" role="alert">{error}</span></div>
{/if}

<style>
  .buttons {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .error-text {
    color: var(--danger, #c0392b);
  }
</style>
