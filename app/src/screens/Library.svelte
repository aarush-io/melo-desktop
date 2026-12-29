<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { onMount, untrack } from "svelte";
  import Cover from "../components/Cover.svelte";
  import { albumPin, pinEntry, pinStore } from "../lib/pins.svelte";
  import MediaTile from "../components/MediaTile.svelte";
  import Icon from "../components/Icon.svelte";
  import TrackList from "../components/TrackList.svelte";
  import ListBar from "../components/ListBar.svelte";
  import { SongList } from "../lib/song-list.svelte";
  import YouTubeLibrary, { libraryParts } from "../components/youtube/YouTubeLibrary.svelte";
  import { youtube } from "../lib/youtube.svelte";
  import { likes } from "../lib/likes.svelte";
  import { playlists } from "../lib/playlists.svelte";
  import SpotifyLibrary, { spotifyParts } from "../components/spotify/SpotifyLibrary.svelte";
  import SpotifyPlaylistView from "../components/spotify/SpotifyPlaylistView.svelte";
  import { spotify } from "../lib/spotify.svelte";
  import Downloads from "../components/Downloads.svelte";
  import {
    addLibraryFolder,
    albumTracks,
    libraryAlbums,
    libraryFolders,
    libraryTracks,
    onLibraryChanged,
    onScanProgress,
    player,
    removeLibraryFolder,
    rescanLibrary,
  } from "../lib/api";
  import { albumLength } from "../lib/format";
  import type { Album, Folder, ScanProgress, Track } from "../lib/types";

  /** A local tab, or a service with the part of its library it shows. */
  type Tab = "albums" | "songs" | "folders" | "downloads" | "youtube" | "spotify";
  const tabs: { id: Tab; label: string }[] = [
    { id: "albums", label: "Albums" },
    { id: "songs", label: "Songs" },
    { id: "folders", label: "Folders" },
    { id: "downloads", label: "Downloads" },
  ];
  let part = $state(0);
  let spotifyPart = $state(0);

  let tab = $state<Tab>("albums");
  let albums = $state<Album[]>([]);
  let songs = $state.raw<Track[]>([]);
  let folders = $state<Folder[]>([]);
  const listOf = (items: Track[]) =>
    new SongList<Track>({
      id: "local:songs",
      first: { items, next: null },
      fields: (s) => ({ title: s.title, artist: s.artist, album: s.album, ms: s.duration_ms }),
      play: async (tracks, start) => {
        play(player.playTracks(tracks.map((s) => s.id), start));
        return null;
      },
    });
  let songList = $state.raw(listOf([]));
  $effect.pre(() => {
    const items = songs;
    songList = untrack(() => {
      const next = listOf(items);
      // A song added to the folder doesn't clear what is being looked for.
      next.query = songList.query;
      return next;
    });
  });
  let open = $state<{ album: Album; tracks: Track[] } | null>(null);
  let scan = $state<ScanProgress | null>(null);
  let error = $state<string | null>(null);
  let loaded = $state(false);

  async function load() {
    try {
      [albums, songs, folders] = await Promise.all([
        libraryAlbums(),
        libraryTracks(),
        libraryFolders(),
      ]);
      if (open) {
        const still = albums.find((a) => a.id === open?.album.id);
        open = still ? { album: still, tracks: await albumTracks(still.id) } : null;
      }
      error = null;
    } catch (e) {
      error = t("Could not load your library: {error}", { error: String(e) });
    } finally {
      loaded = true;
    }
  }

  onMount(() => {
    void load();
    const unlisten = Promise.all([
      onScanProgress((p) => (scan = p.done ? null : p)),
      onLibraryChanged(() => void load()),
    ]);
    return () => void unlisten.then((u) => u.forEach((f) => f()));
  });

  // A pinned album picked in the sidebar.
  $effect(() => {
    const id = pinStore.albumToOpen;
    if (id == null || !loaded) return;
    pinStore.albumToOpen = null;
    const album = albums.find((a) => a.id === id);
    if (album) {
      tab = "albums";
      void openAlbum(album);
    }
  });

  async function openAlbum(album: Album) {
    open = { album, tracks: await albumTracks(album.id) };
  }

  async function addFolder() {
    try {
      const folder = await addLibraryFolder();
      if (folder) {
        folders = await libraryFolders();
        tab = "folders";
      }
    } catch (e) {
      error = t("Could not add the folder: {error}", { error: String(e) });
    }
  }

  async function removeFolder(folder: Folder) {
    await removeLibraryFolder(folder.id);
    await load();
  }

  function play(err: Promise<void>) {
    err.catch((e) => (error = t("Could not play: {error}", { error: String(e) })));
  }
</script>

<section class="library screen-stack">
  {#if spotify.open?.from === "library"}
    <SpotifyPlaylistView page={spotify.open} back={t("Library")} />
  {:else if open}
    {@const album = open.album}
    <button class="back-button" onclick={() => (open = null)}><Icon name="back" size={18} /> {t("Library")}</button>
    <header class="detail-head">
      <div class="art"><Cover art={album.art} size={200} label={album.title} /></div>
      <div class="detail-info">
        <span class="kind-label">{t("Album")}</span>
        <h1>{album.title}</h1>
        <p class="detail-sub">
          {album.artist}{album.year ? ` · ${album.year}` : ""} · {albumLength(
            album.track_count,
            album.duration_ms,
          )}
        </p>
        <div class="detail-actions">
          <button class="primary" onclick={() => play(player.playAlbum(album.id, 0))}
            ><Icon name="play" size={18} /> {t("Play")}</button
          >
          <button
            class="secondary"
            onclick={async () => {
              await player.setShuffle(true);
              play(player.playAlbum(album.id, Math.floor(Math.random() * album.track_count)));
            }}><Icon name="shuffle" size={18} /> {t("Shuffle")}</button
          >
          <button class="secondary" onclick={() => play(player.enqueue(open!.tracks.map((t) => t.id)))}
            ><Icon name="plus" size={18} /> {t("Add to queue")}</button
          >
        </div>
      </div>
    </header>
    <TrackList
      tracks={open.tracks}
      showArt={false}
      showAlbum={false}
      numbered
      onplay={(i) => play(player.playAlbum(album.id, i))}
    />
  {:else}
    <header class="screen-head"><h1>{t("Library")}</h1></header>
    <!-- One row of tabs: your files, then your YouTube Music library. -->
    <div class="tab-rows">
      <div class="tab-strip" role="tablist" aria-label={t("On this computer")}>
        {#each tabs as entry (entry.id)}
          <button
            role="tab"
            aria-selected={tab === entry.id}
            class:selected={tab === entry.id}
            onclick={() => (tab = entry.id)}>{t(entry.label)}</button
          >
        {/each}
      </div>
      <div class="tab-strip" role="tablist" aria-label={t("YouTube Music")}>
        <span class="group-label">{t("YouTube Music")}</span>
        {#if youtube.session.signed_in}
          {#each libraryParts as p, i (p.label)}
            <button
              role="tab"
              aria-selected={tab === "youtube" && part === i}
              class:selected={tab === "youtube" && part === i}
              onclick={() => {
                tab = "youtube";
                part = i;
              }}>{t(p.label)}</button
            >
          {/each}
        {:else}
          <button
            role="tab"
            aria-selected={tab === "youtube"}
            class:selected={tab === "youtube"}
            onclick={() => (tab = "youtube")}>{t("Sign in")}</button
          >
        {/if}
      </div>
      <div class="tab-strip" role="tablist" aria-label={t("Spotify")}>
        <span class="group-label">{t("Spotify")}</span>
        {#if spotify.session.signed_in}
          {#each spotifyParts as p, i (p.label)}
            <button
              role="tab"
              aria-selected={tab === "spotify" && spotifyPart === i}
              class:selected={tab === "spotify" && spotifyPart === i}
              onclick={() => {
                tab = "spotify";
                spotifyPart = i;
              }}>{t(p.label)}</button
            >
          {/each}
        {:else}
          <button
            role="tab"
            aria-selected={tab === "spotify"}
            class:selected={tab === "spotify"}
            onclick={() => (tab = "spotify")}>{t("Sign in")}</button
          >
        {/if}
      </div>
    </div>

    {#if tab === "youtube" && part === 0 && youtube.session.signed_in}
      <div>
        <button
          class="secondary"
          disabled={likes.offline}
          title={likes.offline ? t("Playlists need the network") : undefined}
          onclick={() => (playlists.creating = true)}><Icon name="plus" size={18} /> {t("New playlist")}</button
        >
      </div>
    {/if}

    {#if scan}
      <p class="scan" role="status">
        {t("Scanning {folder}: {seen} files looked at, {added} new", { folder: scan.folder, seen: scan.seen, added: scan.added })}
      </p>
    {/if}
    {#if error}
      <p class="error-box" role="alert">{error}</p>
    {/if}

    {#if tab === "youtube"}
      <YouTubeLibrary {part} />
    {:else if tab === "downloads"}
      <Downloads />
    {:else if tab === "spotify"}
      <SpotifyLibrary part={spotifyPart} />
    {:else if loaded && folders.length === 0}
      <div class="empty-state">
        <Icon name="folder" size={40} />
        <h2>{t("Add your music")}</h2>
        <p>{t("Pick a folder with music files. Melo reads their tags and covers, and keeps watching for new ones each time it starts.")}</p>
        <button class="primary" onclick={addFolder}><Icon name="plus" size={18} /> {t("Add a folder")}</button>
      </div>
    {:else if tab === "albums"}
      <div class="tile-grid">
        {#each albums as album (album.id)}
          <MediaTile
            title={album.title}
            subtitle={album.artist}
            art={album.art}
            onopen={() => openAlbum(album)}
            onplay={() => play(player.playAlbum(album.id, 0))}
            menu={() => [
              { label: t("Play"), icon: "play", run: () => play(player.playAlbum(album.id, 0)) },
              { label: t("Open"), icon: "forward", run: () => void openAlbum(album) },
              pinEntry(albumPin(album)),
            ]}
          />
        {/each}
      </div>
    {:else if tab === "songs"}
      {#if songs.length > 1}<ListBar list={songList} label={t("Find in your songs")} />{/if}
      <TrackList tracks={songList.shown} onplay={(i) => songList.playFrom(i)} />
    {:else}
      <div class="folders">
        {#each folders as folder (folder.id)}
          <div class="folder">
            <Icon name="folder" />
            <span class="path" title={folder.path}>{folder.path}</span>
            <span class="muted">{t("{count} songs", { count: folder.track_count })}</span>
            <button class="secondary" onclick={() => removeFolder(folder)}>{t("Remove")}</button>
          </div>
        {/each}
        <div class="folder-actions">
          <button class="primary" onclick={addFolder}><Icon name="plus" size={18} /> {t("Add a folder")}</button>
          <button class="secondary" onclick={() => rescanLibrary()}
            ><Icon name="refresh" size={18} /> {t("Scan again")}</button
          >
        </div>
      </div>
    {/if}
  {/if}
</section>

<style>
  .tab-rows {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
  }

  .group-label {
    align-self: center;
    padding: 0 var(--space-2) 0 var(--space-3);
    color: var(--text-muted);
    font-size: var(--text-xs);
    font-weight: var(--weight-bold);
    text-transform: var(--label-case);
    font-family: var(--font-label);
    letter-spacing: 0.04em;
  }

  .scan,
  .muted {
    color: var(--text-muted);
    font-size: var(--text-sm);
  }

  .art :global(.cover) {
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-1);
  }

  .folders {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .folder {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-3) var(--space-4);
    border-radius: var(--radius-md);
    background: var(--surface-1);
    border: var(--border-width) solid var(--border);
  }

  .path {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .folder-actions {
    display: flex;
    gap: var(--space-2);
    margin-top: var(--space-2);
  }
</style>
