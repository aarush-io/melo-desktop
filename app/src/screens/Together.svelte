<script lang="ts">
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
        ? `Connected, ${room.round_trip_ms} ms to the server`
        : "Connected"
      : room.connection === "connecting"
        ? "Connecting"
        : "Offline",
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
      error = `Could not ${what}: ${String(e)}`;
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
      error = "Could not copy the link.";
    }
  }
</script>

<section class="together screen-stack">
  <header class="screen-head"><h1>Together</h1></header>

  {#if room.code}
    <div>
      <h2 class="section-title">{room.name || `Room ${room.code}`}</h2>
      <div class="card-group">
        <div class="card-row">
          <span>
            Code <strong class="code">{room.code}</strong>
            <small>{status}</small>
          </span>
          <span class="buttons">
            {#if together.isHost}
              <button class="secondary" disabled={busy} onclick={() => run("end the room", togetherEnd)}
                >End room</button
              >
            {/if}
            <button class="secondary" disabled={busy} onclick={() => run("leave the room", () => togetherLeave())}
              >Leave</button
            >
          </span>
        </div>
        {#if links}
          <div class="card-row">
            <span>
              Invite link
              <small class="wrap">{links.web}</small>
            </span>
            <button class="secondary" onclick={() => copy(links!.web)}
              >{copied === links.web ? "Copied" : "Copy"}</button
            >
          </div>
        {/if}
        <div class="card-row">
          <span>
            {#if room.playback.track}
              {room.playback.track.title}
              <small>
                {room.playback.track.artist}{room.playback.isPlaying ? "" : " · Paused"}
              </small>
            {:else}
              Nothing playing
              <small>
                {together.isHost
                  ? "Play a song from YouTube Music or Spotify and the room hears it."
                  : `Waiting for ${host?.displayName ?? "the host"} to play something.`}
              </small>
            {/if}
          </span>
        </div>
        {#if together.isHost}
          <label class="card-row">
            <span>
              Listeners can add songs
              <small>Their songs go into your queue after the one playing.</small>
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
      <h2 class="section-title">People ({room.members.length} of {room.max_members})</h2>
      <div class="card-group">
        {#each room.members as m (m.memberId)}
          <div class="card-row">
            <span class="person">
              <Icon name="user" size={18} />
              <span>
                {m.displayName}{m.memberId === room.you?.memberId ? " (you)" : ""}
                <small>{m.isHost ? "Host" : "Listener"}{m.connected ? "" : " · Away"}</small>
              </span>
            </span>
            {#if together.isHost && !m.isHost}
              <span class="buttons">
                <button class="secondary" onclick={() => togetherMakeHost(m.memberId)}>Make host</button>
                <button class="secondary" onclick={() => togetherKick(m.memberId)}>Remove</button>
              </span>
            {/if}
          </div>
        {/each}
      </div>
    </div>

    {#if upNext.length}
      <div>
        <h2 class="section-title">Up next in the room</h2>
        <div class="card-group">
          {#each upNext as t, i (`${i}:${t.videoId}`)}
            <div class="card-row">
              <span>
                {t.title}
                <small>{t.artist}{t.addedBy ? ` · added by ${t.addedBy}` : ""}</small>
              </span>
            </div>
          {/each}
        </div>
      </div>
    {/if}
  {:else}
    <p class="quiet intro">
      Listen at the same moment as friends on Melo, on phones and computers. The host plays the music;
      everyone else hears it in step.
    </p>

    <div>
      <h2 class="section-title">Join a room</h2>
      <div class="card-group">
        <div class="card-row">
          <input
            type="text"
            class="grow"
            placeholder="Room code or invite link"
            bind:value={invite}
            onkeydown={(e) => e.key === "Enter" && look()}
          />
          <button class="secondary" disabled={busy || !invite.trim()} onclick={look}>Find</button>
        </div>
        {#if preview}
          <div class="card-row">
            <span>
              {preview.name || `${preview.hostName}'s room`}
              <small>
                {preview.memberCount} of {preview.maxMembers} people
                {#if preview.trackTitle}· Playing {preview.trackTitle}{/if}
              </small>
            </span>
            <button class="primary" disabled={busy || preview.isFull} onclick={() => join(invite)}
              >{preview.isFull ? "Full" : "Join"}</button
            >
          </div>
        {/if}
      </div>
    </div>

    <div>
      <h2 class="section-title">Start a room</h2>
      <div class="card-group">
        <label class="card-row">
          <span>Name <small>Optional</small></span>
          <input type="text" maxlength="48" placeholder="Friday night" bind:value={roomName} />
        </label>
        <label class="card-row">
          <span>
            Show it to others on the server
            <small>Anyone using the same server can find and join it.</small>
          </span>
          <input type="checkbox" bind:checked={discoverable} />
        </label>
        <label class="card-row">
          <span>Listeners can add songs</span>
          <input type="checkbox" bind:checked={guestsCanQueue} />
        </label>
        <div class="card-row">
          <span class="quiet">You'll be the host. Your music plays for everyone.</span>
          <button class="primary" disabled={busy} onclick={start}>Start room</button>
        </div>
      </div>
    </div>

    <div>
      <h2 class="section-title with-action">
        Open rooms
        <button class="icon-button" aria-label="Refresh" title="Refresh" onclick={loadRooms}
          ><Icon name="refresh" size={16} /></button
        >
      </h2>
      <div class="card-group">
        {#if rooms === null}
          <div class="card-row"><span class="quiet">Looking</span></div>
        {:else}
          {#each rooms as r (r.code)}
            <div class="card-row">
              <span>
                {r.name || `${r.hostName}'s room`}
                <small>
                  {r.memberCount} of {r.maxMembers} people{r.trackTitle ? ` · ${r.trackTitle}` : ""}
                </small>
              </span>
              <button class="secondary" disabled={busy || r.memberCount >= r.maxMembers} onclick={() => join(r.code)}
                >Join</button
              >
            </div>
          {:else}
            <div class="card-row"><span class="quiet">No open rooms right now.</span></div>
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
