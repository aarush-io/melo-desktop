<script lang="ts">
  // "Add to playlist": picks one of the account's playlists for a song, or makes a new one.
  // From the Library it opens straight on the new playlist.
  import { t } from "../../lib/i18n.svelte";
  import { playlistChoices } from "../../lib/api";
  import { playlists } from "../../lib/playlists.svelte";
  import type { PlaylistChoice, YouTubePrivacy } from "../../lib/types";
  import Cover from "../Cover.svelte";
  import Icon from "../Icon.svelte";

  let dialog: HTMLDialogElement | undefined = $state();
  let search: HTMLInputElement | undefined = $state();
  let nameBox: HTMLInputElement | undefined = $state();
  let list: HTMLElement | undefined = $state();

  let choices = $state<PlaylistChoice[] | null>(null);
  let failed = $state(false);
  let query = $state("");
  /** 0 is "New playlist", then the playlists shown. */
  let picked = $state(0);
  /** The playlist that has the song already, being asked about. */
  let asking = $state<PlaylistChoice | null>(null);
  let adding = $state<string | null>(null);
  let making = $state(false);
  let name = $state("");
  let privacy = $state<YouTubePrivacy>("private");
  let error = $state<string | null>(null);
  let busy = $state(false);
  let ticket = 0;

  const song = $derived(playlists.picking);
  const open = $derived(song !== null || playlists.creating);
  const shown = $derived(
    (choices ?? [])
      .filter((c) => !playlists.isDeleted(`VL${c.playlist_id}`))
      .map((c) => ({ ...c, title: playlists.name(`VL${c.playlist_id}`, c.title) }))
      .filter((c) => c.title.toLowerCase().includes(query.trim().toLowerCase())),
  );

  const privacies: { value: YouTubePrivacy; label: string }[] = [
    { value: "private", label: "Only me" },
    { value: "unlisted", label: "Anyone with the link" },
    { value: "public", label: "Everyone" },
  ];

  $effect(() => {
    if (!open) {
      dialog?.close();
      return;
    }
    choices = null;
    query = "";
    picked = 0;
    asking = null;
    adding = null;
    name = "";
    privacy = "private";
    error = null;
    busy = false;
    making = playlists.creating;
    dialog?.showModal();
    if (song) void load(song.id);
  });
  $effect(() => {
    if (!open) return;
    if (making) nameBox?.focus();
    else if (!asking) search?.focus();
  });

  async function load(id: string) {
    const mine = ++ticket;
    failed = false;
    choices = null;
    try {
      const found = await playlistChoices(id);
      if (mine === ticket) choices = found;
    } catch {
      if (mine === ticket) failed = true;
    }
  }

  function close() {
    ticket++;
    playlists.picking = null;
    playlists.creating = false;
  }

  async function add(choice: PlaylistChoice, again = false) {
    if (!song || adding) return;
    if (choice.has_song && !again) {
      asking = choice;
      return;
    }
    const mine = ticket;
    adding = choice.playlist_id;
    // A failure says so in a note, with Try again.
    await playlists.add(song, { id: choice.playlist_id, title: choice.title });
    if (mine === ticket) close();
  }

  async function make(e: SubmitEvent) {
    e.preventDefault();
    if (!name.trim() || busy) return;
    const mine = ticket;
    busy = true;
    error = null;
    const why = await playlists.create(name.trim(), privacy, song);
    if (mine !== ticket) return;
    busy = false;
    if (why) error = why;
    else close();
  }

  function pick(i: number) {
    if (i === 0) {
      name = query.trim();
      making = true;
      return;
    }
    const choice = shown[i - 1];
    if (choice) void add(choice);
  }

  function onsearchkey(e: KeyboardEvent) {
    const last = shown.length;
    if (e.key === "ArrowDown") picked = Math.min(last, picked + 1);
    else if (e.key === "ArrowUp") picked = Math.max(0, picked - 1);
    else if (e.key === "Enter") pick(picked);
    else return;
    e.preventDefault();
    queueMicrotask(() => list?.querySelector(".picked")?.scrollIntoView({ block: "nearest" }));
  }

  // Before the rest of Melo sees them, so Space doesn't also pause the music.
  function onkeydown(e: KeyboardEvent) {
    e.stopPropagation();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_click_events_have_key_events -->
<dialog
  bind:this={dialog}
  aria-labelledby="picker-title"
  oncancel={(e) => {
    // Esc steps back to the list before it leaves.
    if (asking || (making && song)) {
      e.preventDefault();
      asking = null;
      making = false;
    }
  }}
  onclose={close}
  {onkeydown}
  onclick={(e) => e.target === dialog && close()}
>
  <div class="box">
    {#if making}
      <h2 id="picker-title">{t("New playlist")}</h2>
      <form onsubmit={make}>
        <label>
          <span>{t("Name")}</span>
          <input type="text" bind:this={nameBox} bind:value={name} maxlength="150" autocomplete="off" />
        </label>
        <fieldset>
          <legend>{t("Who can see it")}</legend>
          {#each privacies as p (p.value)}
            <label class="radio"><input type="radio" name="privacy" value={p.value} bind:group={privacy} /> {t(p.label)}</label>
          {/each}
        </fieldset>
        {#if error}<p class="error-box" role="alert">{error}</p>{/if}
        <div class="acts">
          <button type="button" class="secondary" onclick={() => (song ? (making = false) : close())}
            >{song ? t("Back") : t("Cancel")}</button
          >
          <button type="submit" class="primary" disabled={!name.trim() || busy}>
            {#if busy}<span class="spinner"></span>{/if}
            {song ? t("Create and add song") : t("Create")}
          </button>
        </div>
      </form>
    {:else if asking}
      <h2 id="picker-title">{t("Add it a second time?")}</h2>
      <p class="why">
        {t("“{title}” is already in {playlist}.", { title: song?.title ?? "", playlist: asking.title })}
      </p>
      <div class="acts">
        <!-- svelte-ignore a11y_autofocus -->
        <button class="secondary" autofocus onclick={() => (asking = null)}>{t("Back")}</button>
        <button class="primary" disabled={adding !== null} onclick={() => asking && add(asking, true)}
          >{#if adding}<span class="spinner"></span>{/if}{t("Add again")}</button
        >
      </div>
    {:else}
      <h2 id="picker-title">{t("Add “{title}” to", { title: song?.title ?? "" })}</h2>
      <input
        type="search"
        bind:this={search}
        bind:value={query}
        oninput={() => (picked = query.trim() && shown.length ? 1 : 0)}
        onkeydown={onsearchkey}
        placeholder={t("Find a playlist")}
        aria-label={t("Find a playlist")}
        role="combobox"
        aria-expanded="true"
        aria-controls="picker-list"
        aria-activedescendant={`picker-${picked}`}
        autocomplete="off"
        spellcheck="false"
      />
      <ul id="picker-list" role="listbox" bind:this={list} aria-label={t("Playlists")}>
        <li
          id="picker-0"
          role="option"
          aria-selected={picked === 0}
          class:picked={picked === 0}
          onmousemove={() => (picked = 0)}
          onclick={() => pick(0)}
        >
          <span class="new"><Icon name="plus" size={18} /></span>
          <span class="name">{t("New playlist")}</span>
        </li>
        {#each shown as choice, i (choice.playlist_id)}
          <li
            id={`picker-${i + 1}`}
            role="option"
            aria-selected={picked === i + 1}
            class:picked={picked === i + 1}
            aria-disabled={adding !== null}
            onmousemove={() => (picked = i + 1)}
            onclick={() => pick(i + 1)}
          >
            <Cover art={null} url={choice.thumbnail} size={40} />
            <span class="name">
              {choice.title}
              {#if choice.has_song}<small>{t("Already has this song")}</small>
              {:else if choice.subtitle}<small>{choice.subtitle}</small>{/if}
            </span>
            {#if adding === choice.playlist_id}<span class="spinner" aria-label={t("Adding")}></span>
            {:else if choice.has_song}<Icon name="check" size={18} />{/if}
          </li>
        {/each}
      </ul>
      <div class="state" role="status">
        {#if failed}
          <span>{t("Couldn't load your playlists.")}</span>
          <button class="secondary" onclick={() => {
              if (song) void load(song.id);
              // This button goes; typing carries on in the box.
              search?.focus();
            }}>{t("Try again")}</button>
        {:else if choices === null}
          <span class="spinner"></span> {t("Loading your playlists…")}
        {:else if choices.length === 0}
          {t("You have no playlists yet.")}
        {:else if shown.length === 0}
          {t("No playlist has that name.")}
        {/if}
      </div>
    {/if}
  </div>
</dialog>

<style>
  dialog {
    width: min(460px, calc(100% - 2 * var(--space-5)));
    max-height: min(620px, calc(100% - 2 * var(--space-6)));
    margin: auto;
    padding: 0;
    border: var(--border-width) solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--surface-solid);
    box-shadow: var(--shadow-dialog), var(--rim);
    color: var(--text-primary);
    overflow: hidden;
  }

  dialog[open] {
    display: flex;
    animation: pop var(--duration-normal) var(--ease-emphasized);
  }

  dialog::backdrop {
    background: var(--scrim);
  }

  .box {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    min-width: 0;
    padding: var(--space-5);
  }

  h2 {
    margin: 0;
    font-family: var(--font-display);
    font-size: var(--text-lg);
    overflow-wrap: anywhere;
  }

  .why {
    margin: 0;
    color: var(--text-secondary);
  }

  input[type="search"],
  input[type="text"] {
    width: 100%;
  }

  ul {
    margin: 0 calc(-1 * var(--space-2));
    padding: 0;
    list-style: none;
    overflow-y: auto;
    min-height: 0;
  }

  li {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2);
    border-radius: var(--radius-md);
    cursor: pointer;
  }

  li.picked {
    background: var(--surface-2);
  }

  .new {
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    border-radius: var(--radius-sm);
    background: var(--surface-3);
  }

  .name {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
    font-weight: var(--weight-medium);
    overflow-wrap: anywhere;
  }

  .name small {
    color: var(--text-secondary);
    font-size: var(--text-sm);
    font-weight: var(--weight-regular);
  }

  .state {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    color: var(--text-secondary);
  }

  .state:empty {
    display: none;
  }

  form {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  form label {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  fieldset {
    margin: 0;
    padding: 0;
    border: none;
  }

  legend {
    padding: 0;
    margin-bottom: var(--space-1);
  }

  form .radio {
    flex-direction: row;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-1) 0;
  }

  .acts {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
  }

  @keyframes pop {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }
</style>
