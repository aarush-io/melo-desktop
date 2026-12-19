<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { onMount } from "svelte";
  import Icon from "../components/Icon.svelte";
  import {
    togetherCreate,
    togetherEnd,
    togetherJoin,
    togetherKick,
    togetherLeave,
    togetherLinks,
    togetherMakeHost,
    togetherPreview,
    togetherRooms,
    togetherSetGuestsCanQueue,
  } from "../lib/api";
  import { together } from "../lib/together.svelte";
  import type { RoomListing, RoomPreview, TogetherLinks } from "../lib/types";

  let roomName = $state("");
  let discoverable = $state(false);
  let guestsCanQueue = $state(true);
  let invite = $state("");
  let preview = $state<RoomPreview | null>(null);
  let rooms = $state<RoomListing[] | null>(null);
  let links = $state<TogetherLinks | null>(null);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let copied = $state<string | null>(null);

  const room = $derived(together.room);
  const host = $derived(room.members.find((m) => m.isHost) ?? null);
  const upNext = $derived.by(() => {
    const at = room.queue.items.findIndex(
      (t, i) => i >= Math.max(room.queue.index, 0) && t.videoId === room.playback.track?.videoId,
    );
    return at >= 0 ? room.queue.items.slice(at + 1) : [];
  });
  const status = $derived(
    room.connection === "live"
      ? room.clock_synced
        ? t("Connected, {ms} ms to the server", { ms: room.round_trip_ms })
        : t("Connected")
      : room.connection === "connecting"
        ? t("Connecting")
        : t("Offline"),
  );

  // A link that opened the app fills in the invite.
  $effect(() => {
    if (together.invite) {
      invite = together.invite;
      together.invite = null;
      void look();
    }
  });

  $effect(() => {
    if (room.code) {
      togetherLinks()
        .then((l) => (links = l))
        .catch(() => {});
    } else {
      links = null;
    }
  });

  onMount(() => {
    void loadRooms();
  });

  async function run(what: string, work: () => Promise<unknown>) {
    busy = true;
    error = null;
    try {
      await work();
    } catch (e) {
      error = t("Could not {what}: {error}", { what: t(what), error: String(e) });
    } finally {
      busy = false;
    }
  }

  async function loadRooms() {
    try {
      rooms = await togetherRooms();
    } catch {
      rooms = [];
    }
  }

  const start = () =>
    run("start the room", () => togetherCreate(roomName, discoverable, guestsCanQueue));

  async function look() {
    if (!invite.trim()) return;
    await run("find that room", async () => {
      preview = await togetherPreview(invite);
    });
  }

  const join = (code: string) =>
    run("join the room", async () => {
      await togetherJoin(code);
      preview = null;
      invite = "";
    });

  async function copy(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      copied = text;
      setTimeout(() => (copied = null), 2000);
    } catch {
      error = t("Could not copy the link.");
    }
  }
</script>

<section class="together screen-stack">
  <header class="screen-head"><h1>{t("Together")}</h1></header>

  {#if room.code}
    <div>
      <h2 class="section-title">{room.name || t("Room {code}", { code: room.code })}</h2>
      <div class="card-group">
        <div class="card-row">
          <span>
            {t("Code")} <strong class="code">{room.code}</strong>
            <small>{status}</small>
          </span>
          <span class="buttons">
            {#if together.isHost}
              <button class="secondary" disabled={busy} onclick={() => run("end the room", togetherEnd)}
                >{t("End room")}</button
              >
            {/if}
            <button class="secondary" disabled={busy} onclick={() => run("leave the room", () => togetherLeave())}
              >{t("Leave")}</button
            >
          </span>
        </div>
        {#if links}
          <div class="card-row">
            <span>
              {t("Invite link")}
              <small class="wrap">{links.web}</small>
            </span>
            <button class="secondary" onclick={() => copy(links!.web)}
              >{copied === links.web ? t("Copied") : t("Copy")}</button
            >
          </div>
        {/if}
        <div class="card-row">
          <span>
            {#if room.playback.track}
              {room.playback.track.title}
              <small>
                {room.playback.track.artist}{room.playback.isPlaying ? "" : ` · ${t("Paused")}`}
              </small>
            {:else}
              {t("Nothing playing")}
              <small>
                {together.isHost
                  ? t("Play a song from YouTube Music or Spotify and the room hears it.")
                  : host?.displayName ? t("Waiting for {name} to play something.", { name: host.displayName }) : t("Waiting for the host to play something.")}
              </small>
            {/if}
          </span>
        </div>
        {#if together.isHost}
          <label class="card-row">
            <span>
              {t("Listeners can add songs")}
              <small>{t("Their songs go into your queue after the one playing.")}</small>
            </span>
            <input
              type="checkbox"
              checked={room.guests_can_queue}
              onchange={(e) => togetherSetGuestsCanQueue(e.currentTarget.checked)}
            />
          </label>
        {/if}
      </div>
    </div>

    <div>
      <h2 class="section-title">{t("People ({count} of {max})", { count: room.members.length, max: room.max_members })}</h2>
      <div class="card-group">
        {#each room.members as m (m.memberId)}
          <div class="card-row">
            <span class="person">
              <Icon name="user" size={18} />
              <span>
                {m.displayName}{m.memberId === room.you?.memberId ? " (you)" : ""}
                <small>{m.isHost ? t("Host") : t("Listener")}{m.connected ? "" : ` · ${t("Away")}`}</small>
              </span>
            </span>
            {#if together.isHost && !m.isHost}
              <span class="buttons">
                <button class="secondary" onclick={() => togetherMakeHost(m.memberId)}>{t("Make host")}</button>
                <button class="secondary" onclick={() => togetherKick(m.memberId)}>{t("Remove")}</button>
              </span>
            {/if}
          </div>
        {/each}
      </div>
    </div>

    {#if upNext.length}
      <div>
        <h2 class="section-title">{t("Up next in the room")}</h2>
        <div class="card-group">
          {#each upNext as song, i (`${i}:${song.videoId}`)}
            <div class="card-row">
              <span>
                {song.title}
                <small>{song.artist}{song.addedBy ? ` · ${t("added by {name}", { name: song.addedBy })}` : ""}</small>
              </span>
            </div>
          {/each}
        </div>
      </div>
    {/if}
  {:else}
    <p class="quiet intro">
      {t("Listen at the same moment as friends on Melo, on phones and computers. The host plays the music; everyone else hears it in step.")}
    </p>

    <div>
      <h2 class="section-title">{t("Join a room")}</h2>
      <div class="card-group">
        <div class="card-row">
          <input
            type="text"
            class="grow"
            placeholder={t("Room code or invite link")}
            bind:value={invite}
            onkeydown={(e) => e.key === "Enter" && look()}
          />
          <button class="secondary" disabled={busy || !invite.trim()} onclick={look}>{t("Find")}</button>
        </div>
        {#if preview}
          <div class="card-row">
            <span>
              {preview.name || t("{name}'s room", { name: preview.hostName })}
              <small>
                {t("{count} of {max} people", { count: preview.memberCount, max: preview.maxMembers })}
                {#if preview.trackTitle}· {t("Playing {title}", { title: preview.trackTitle })}{/if}
              </small>
            </span>
            <button class="primary" disabled={busy || preview.isFull} onclick={() => join(invite)}
              >{preview.isFull ? t("Full") : t("Join")}</button
            >
          </div>
        {/if}
      </div>
    </div>

    <div>
      <h2 class="section-title">{t("Start a room")}</h2>
      <div class="card-group">
        <label class="card-row">
          <span>{t("Name")} <small>{t("Optional")}</small></span>
          <input type="text" maxlength="48" placeholder={t("Friday night")} bind:value={roomName} />
        </label>
        <label class="card-row">
          <span>
            {t("Show it to others on the server")}
            <small>{t("Anyone using the same server can find and join it.")}</small>
          </span>
          <input type="checkbox" bind:checked={discoverable} />
        </label>
        <label class="card-row">
          <span>{t("Listeners can add songs")}</span>
          <input type="checkbox" bind:checked={guestsCanQueue} />
        </label>
        <div class="card-row">
          <span class="quiet">{t("You'll be the host. Your music plays for everyone.")}</span>
          <button class="primary" disabled={busy} onclick={start}>{t("Start room")}</button>
        </div>
      </div>
    </div>

    <div>
      <h2 class="section-title with-action">
        {t("Open rooms")}
        <button class="icon-button" aria-label={t("Refresh")} title={t("Refresh")} onclick={loadRooms}
          ><Icon name="refresh" size={16} /></button
        >
      </h2>
      <div class="card-group">
        {#if rooms === null}
          <div class="card-row"><span class="quiet">{t("Looking")}</span></div>
        {:else}
          {#each rooms as r (r.code)}
            <div class="card-row">
              <span>
                {r.name || t("{name}'s room", { name: r.hostName })}
                <small>
                  {t("{count} of {max} people", { count: r.memberCount, max: r.maxMembers })}{r.trackTitle ? ` · ${r.trackTitle}` : ""}
                </small>
              </span>
              <button class="secondary" disabled={busy || r.memberCount >= r.maxMembers} onclick={() => join(r.code)}
                >{t("Join")}</button
              >
            </div>
          {:else}
            <div class="card-row"><span class="quiet">{t("No open rooms right now.")}</span></div>
          {/each}
        {/if}
      </div>
    </div>
  {/if}

  {#if error}<p class="error-box" role="alert">{error}</p>{/if}
</section>

<style>
  .code {
    font-family: var(--font-mono, monospace);
    letter-spacing: 0.1em;
  }

  .buttons {
    display: flex;
    gap: var(--space-2);
  }

  .person {
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }

  .grow {
    flex: 1;
  }

  .wrap {
    word-break: break-all;
  }

  .intro {
    margin: 0;
    max-width: 60ch;
  }

  .together {
    max-width: 720px;
  }

  .with-action {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
</style>
