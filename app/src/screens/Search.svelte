<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import Icon from "../components/Icon.svelte";
  import MediaTile from "../components/MediaTile.svelte";
  import Shelf from "../components/youtube/Shelf.svelte";
  import SpotifyPlaylistView from "../components/spotify/SpotifyPlaylistView.svelte";
  import SpotifySongRow from "../components/spotify/SpotifySongRow.svelte";
  import { searchStore as s, type SearchTab } from "../lib/search.svelte";
  import { spotify } from "../lib/spotify.svelte";
  import { addons } from "../lib/addons.svelte";
  import { playerStore } from "../lib/player.svelte";
  import SongRow from "../components/youtube/SongRow.svelte";
  import type { AddonRow, YouTubeSong } from "../lib/types";

  /** Bumped by the app to put the cursor in the search box. */
  let { focus = 0 }: { focus?: number } = $props();

  let input: HTMLInputElement | undefined = $state();
  $effect(() => {
    void focus;
    input?.focus();
    input?.select();
  });

  const youtubeTabs: { id: SearchTab; label: string }[] = [
    { id: "all", label: "All" },
    { id: "songs", label: "Songs" },
    { id: "videos", label: "Videos" },
    { id: "albums", label: "Albums" },
    { id: "artists", label: "Artists" },
    { id: "playlists", label: "Playlists" },
  ];
  // Spotify's results get their own tab once signed in to it.
  // Spotify's results get their own tab once signed in to it, and add-ons' once one is on.
  const tabs = $derived([
    ...youtubeTabs,
    ...(spotify.session.signed_in ? [{ id: "spotify" as const, label: "Spotify" }] : []),
    ...(addons.anyOn ? [{ id: "addons" as const, label: "Add-ons" }] : []),
  ]);
  $effect(() => {
    if (!spotify.session.signed_in && s.tab === "spotify") s.tab = "all";
    if (!addons.anyOn && s.tab === "addons") s.tab = "all";
  });

  function addonSong(row: AddonRow): YouTubeSong {
    return {
      video_id: `addon:${row.addon_id}/${row.id}`,
      title: row.title,
      artist: row.artist,
      artists: [{ name: row.artist, browse_id: null }],
      album: row.hi_res ? `${row.album} · Hi-Res` : row.lossless ? `${row.album} · Lossless` : row.album,
      album_id: null,
      duration_ms: row.duration_ms,
      thumbnail: row.artwork,
      explicit: false,
      set_video_id: null,
    };
  }

  /** The suggestion picked with the arrow keys, or -1 for what was typed. */
  let picked = $state(-1);
  let suggestTimer: ReturnType<typeof setTimeout> | undefined;

  function oninput() {
    picked = -1;
    clearTimeout(suggestTimer);
    suggestTimer = setTimeout(() => void s.suggest(s.query), 150);
  }

  function submit(e: SubmitEvent) {
    e.preventDefault();
    clearTimeout(suggestTimer);
    const query = picked >= 0 ? (s.suggestions[picked] ?? s.query) : s.query;
    picked = -1;
    s.clearSuggestions();
    void s.search(query);
  }

  function onkeydown(e: KeyboardEvent) {
    if (s.suggestions.length === 0) return;
    if (e.key === "ArrowDown") {
      e.preventDefault();
      picked = Math.min(s.suggestions.length - 1, picked + 1);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      picked = Math.max(-1, picked - 1);
    } else if (e.key === "Escape") {
      s.clearSuggestions();
      picked = -1;
    }
  }

  function choose(suggestion: string) {
    clearTimeout(suggestTimer);
    s.clearSuggestions();
    picked = -1;
    void s.search(suggestion);
  }

  function pickTab(tab: SearchTab) {
    if (s.searched) void s.search(s.searched, tab);
    else s.tab = tab;
  }

  const empty = $derived(
    s.tab === "all"
      ? s.shelves.length === 0
      : s.tab === "spotify"
        ? s.spotify.songs.length === 0 && s.spotify.playlists.length === 0
        : s.tab === "addons"
          ? s.addonRows.length === 0
          : s.items.length === 0,
  );
</script>

<section class="search screen-stack">
  {#if spotify.open?.from === "search"}
    <SpotifyPlaylistView page={spotify.open} back={t("Search")} />
  {:else}
  <header class="screen-head"><h1>{t("Search")}</h1></header>
  <form class="box" onsubmit={submit} role="search">
    <Icon name="search" size={20} />
    <input
      bind:this={input}
      bind:value={s.query}
      {oninput}
      {onkeydown}
      onblur={() => setTimeout(() => s.clearSuggestions(), 150)}
      type="search"
      placeholder={t("Search songs, albums, artists and playlists")}
      aria-label={t("Search YouTube Music")}
      aria-autocomplete="list"
      autocomplete="off"
      spellcheck="false"
    />
    {#if s.searching}
      <span class="spinner" aria-label={t("Searching")}></span>
    {/if}
    {#if s.suggestions.length > 0}
      <ul class="suggestions" role="listbox" aria-label={t("Suggestions")}>
        {#each s.suggestions as suggestion, i (suggestion)}
          <li role="option" aria-selected={picked === i}>
            <button
              type="button"
              class:picked={picked === i}
              onmousedown={(e) => e.preventDefault()}
              onclick={() => choose(suggestion)}
              ><Icon name="search" size={16} /> {suggestion}</button
            >
          </li>
        {/each}
      </ul>
    {/if}
  </form>

  <div class="tab-strip" role="tablist">
    {#each tabs as entry (entry.id)}
      <button
        role="tab"
        aria-selected={s.tab === entry.id}
        class:selected={s.tab === entry.id}
        onclick={() => pickTab(entry.id)}>{t(entry.label)}</button
      >
    {/each}
  </div>

  {#if s.error}
    <p class="error-box" role="alert">{s.error}</p>
  {/if}

  {#if !empty}
    <div class="results" class:dim={s.searching}>
      {#if s.tab === "all"}
        {#each s.shelves as shelf, i (i)}
          <Shelf {shelf} />
        {/each}
      {:else if s.tab === "addons"}
        <div class="spotify-part">
          {#each s.addonRows as row, i (`${row.addon_id}/${row.id}`)}
            <SongRow
              song={addonSong(row)}
              playing={playerStore.state.track?.addon?.track_id === row.id &&
                playerStore.state.track?.addon?.addon_id === row.addon_id}
              onplay={() => addons.play(s.addonRows, "play", i)}
              onplaynext={() => addons.play([row], "play_next")}
              onenqueue={() => addons.play([row], "enqueue")}
              onradio={null}
              ondownload={null}
            />
          {/each}
        </div>
      {:else if s.tab === "spotify"}
        {#if s.spotify.songs.length > 0}
          <div class="spotify-part">
            <h2>{t("Songs")}</h2>
            {#each s.spotify.songs as song, i (song.uri)}
              <SpotifySongRow {song} onplay={() => spotify.play(s.spotify.songs, "play", i)} />
            {/each}
          </div>
        {/if}
        {#if s.spotify.playlists.length > 0}
          <div class="spotify-part">
            <h2>{t("Playlists")}</h2>
            <div class="tile-grid">
              {#each s.spotify.playlists as playlist (playlist.uri)}
                <MediaTile
                  title={playlist.name}
                  subtitle={playlist.owner}
                  url={playlist.cover}
                  onopen={() => spotify.openPlaylist(playlist, "search")}
                  onplay={() => spotify.playPlaylist(playlist)}
                />
              {/each}
            </div>
          </div>
        {/if}
      {:else}
        <Shelf
          shelf={{
            title: null,
            strapline: null,
            style: "list",
            items: s.items,
            more: null,
            continuation: null,
          }}
        />
        {#if s.continuation}
          <button class="secondary more" onclick={() => s.more()} disabled={s.loadingMore}>
            {#if s.loadingMore}<span class="spinner"></span>{:else}<Icon name="plus" size={16} />{/if}
            {t("Show more")}
          </button>
        {/if}
      {/if}
    </div>
  {:else if s.searched && !s.searching}
    <p class="quiet">{t("Nothing found for “{query}”.", { query: s.searched })}</p>
  {:else if !s.searching}
    <div class="empty-state">
      <Icon name="search" size={40} />
      <h2>{t("Search YouTube Music")}</h2>
      <p>{t("Songs play in Melo's own player, with no ads.")}</p>
    </div>
  {/if}
  {/if}
</section>

<style>
  .box {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: 0 var(--space-4);
    height: 48px;
    border-radius: var(--radius-pill);
    background: var(--surface-2);
    color: var(--text-muted);
    border: 1px solid var(--border);
  }

  .box:focus-within {
    border-color: var(--accent);
  }

  input {
    flex: 1;
    min-width: 0;
    border: none;
    outline: none;
    background: transparent;
    color: var(--text-primary);
    font: inherit;
    font-size: var(--text-md);
  }

  input::-webkit-search-cancel-button {
    display: none;
  }

  .suggestions {
    position: absolute;
    top: calc(100% + 6px);
    left: 0;
    right: 0;
    z-index: 5;
    margin: 0;
    padding: var(--space-1);
    list-style: none;
    border-radius: var(--radius-md);
    border: 1px solid var(--border);
    background: var(--surface-1);
    box-shadow: var(--shadow-1);
  }

  .suggestions button {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    width: 100%;
    padding: var(--space-2) var(--space-3);
    border: none;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text-primary);
    text-align: left;
    cursor: pointer;
  }

  .suggestions button:hover,
  .suggestions button.picked {
    background: var(--surface-2);
  }

  .results {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
  }

  .dim {
    opacity: 0.6;
  }

  .more {
    align-self: flex-start;
  }

  /* Laid out like YouTube Music's shelves above. */
  .spotify-part {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .spotify-part h2 {
    font-size: var(--text-lg);
  }
</style>
