<script lang="ts">
  import { onMount } from "svelte";
  import Cover from "../components/Cover.svelte";
  import Icon from "../components/Icon.svelte";
  import TrackList from "../components/TrackList.svelte";
  import YouTubeLibrary from "../components/youtube/YouTubeLibrary.svelte";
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

  type Tab = "albums" | "songs" | "folders" | "youtube";
  const tabs: { id: Tab; label: string }[] = [
    { id: "albums", label: "Albums" },
    { id: "songs", label: "Songs" },
    { id: "folders", label: "Folders" },
    { id: "youtube", label: "YouTube Music" },
  ];

  let tab = $state<Tab>("albums");
  let albums = $state<Album[]>([]);
  let songs = $state<Track[]>([]);
  let folders = $state<Folder[]>([]);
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
      error = `Could not load your library: ${String(e)}`;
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
      error = `Could not add the folder: ${String(e)}`;
    }
  }

  async function removeFolder(folder: Folder) {
    await removeLibraryFolder(folder.id);
    await load();
  }

  function play(err: Promise<void>) {
    err.catch((e) => (error = `Could not play: ${String(e)}`));
  }
</script>

<section class="library">
  {#if open}
    {@const album = open.album}
    <button class="back" onclick={() => (open = null)}><Icon name="back" size={18} /> Library</button>
    <header class="album-head">
      <div class="art"><Cover art={album.art} size={180} label={album.title} /></div>
      <div class="info">
        <span class="kind">Album</span>
        <h1>{album.title}</h1>
        <p class="by">
          {album.artist}{album.year ? ` · ${album.year}` : ""} · {albumLength(
            album.track_count,
            album.duration_ms,
          )}
        </p>
        <div class="actions">
          <button class="primary" onclick={() => play(player.playAlbum(album.id, 0))}
            ><Icon name="play" size={18} /> Play</button
          >
          <button
            class="secondary"
            onclick={async () => {
              await player.setShuffle(true);
              play(player.playAlbum(album.id, Math.floor(Math.random() * album.track_count)));
            }}><Icon name="shuffle" size={18} /> Shuffle</button
          >
          <button class="secondary" onclick={() => play(player.enqueue(open!.tracks.map((t) => t.id)))}
            ><Icon name="plus" size={18} /> Add to queue</button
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
    <header class="head">
      <h1>Library</h1>
      <div class="tabs" role="tablist">
        {#each tabs as t (t.id)}
          <button
            role="tab"
            aria-selected={tab === t.id}
            class:selected={tab === t.id}
            onclick={() => (tab = t.id)}>{t.label}</button
          >
        {/each}
      </div>
    </header>

    {#if scan}
      <p class="scan" role="status">
        Scanning {scan.folder}: {scan.seen} files looked at, {scan.added} new
      </p>
    {/if}
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}

    {#if tab === "youtube"}
      <YouTubeLibrary />
    {:else if loaded && folders.length === 0}
      <div class="empty">
        <Icon name="folder" size={40} />
        <h2>Add your music</h2>
        <p>Pick a folder with music files. Melo reads their tags and covers, and keeps watching for new ones each time it starts.</p>
        <button class="primary" onclick={addFolder}><Icon name="plus" size={18} /> Add a folder</button>
      </div>
    {:else if tab === "albums"}
      <div class="grid">
        {#each albums as album (album.id)}
          <div class="card">
            <button class="card-open" onclick={() => openAlbum(album)}>
              <Cover art={album.art} size="fill" label={album.title} />
              <span class="card-title">{album.title}</span>
              <span class="card-sub">{album.artist}</span>
            </button>
            <button
              class="card-play"
              title="Play {album.title}"
              onclick={() => play(player.playAlbum(album.id, 0))}><Icon name="play" size={20} /></button
            >
          </div>
        {/each}
      </div>
    {:else if tab === "songs"}
      <TrackList
        tracks={songs}
        onplay={(i) =>
          play(
            player.playTracks(
              songs.map((t) => t.id),
              i,
            ),
          )}
      />
    {:else}
      <div class="folders">
        {#each folders as folder (folder.id)}
          <div class="folder">
            <Icon name="folder" />
            <span class="path" title={folder.path}>{folder.path}</span>
            <span class="muted">{folder.track_count} songs</span>
            <button class="secondary" onclick={() => removeFolder(folder)}>Remove</button>
          </div>
        {/each}
        <div class="folder-actions">
          <button class="primary" onclick={addFolder}><Icon name="plus" size={18} /> Add a folder</button>
          <button class="secondary" onclick={() => rescanLibrary()}
            ><Icon name="refresh" size={18} /> Scan again</button
          >
        </div>
      </div>
    {/if}
  {/if}
</section>

<style>
  .library {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .head {
    display: flex;
    align-items: center;
    gap: var(--space-5);
  }

  h1 {
    font-size: var(--text-2xl);
  }

  .tabs {
    display: flex;
    gap: var(--space-1);
    padding: 3px;
    border-radius: var(--radius-pill);
    background: var(--surface-2);
  }

  .tabs button {
    padding: var(--space-1) var(--space-4);
    border: none;
    border-radius: var(--radius-pill);
    background: transparent;
    color: var(--text-secondary);
    font-weight: var(--weight-medium);
    cursor: pointer;
  }

  .tabs button.selected {
    background: var(--surface-1);
    color: var(--text-primary);
    box-shadow: var(--shadow-1);
  }

  .scan,
  .muted {
    color: var(--text-muted);
    font-size: var(--text-sm);
  }

  .error {
    padding: var(--space-3) var(--space-4);
    border-radius: var(--radius-md);
    background: color-mix(in srgb, #e5484d 15%, transparent);
  }

  button.primary,
  button.secondary {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-4);
    border: none;
    border-radius: var(--radius-pill);
    font-weight: var(--weight-medium);
    cursor: pointer;
  }

  button.primary {
    background: var(--accent);
    color: var(--on-accent);
  }

  button.primary:hover {
    background: var(--accent-strong);
  }

  button.secondary {
    background: var(--surface-2);
    color: var(--text-primary);
  }

  button.secondary:hover {
    background: var(--surface-3);
  }

  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-3);
    margin: var(--space-7) auto;
    max-width: 420px;
    text-align: center;
    color: var(--text-secondary);
  }

  .empty h2 {
    color: var(--text-primary);
    font-size: var(--text-xl);
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(168px, 1fr));
    gap: var(--space-5) var(--space-4);
  }

  .card {
    position: relative;
  }

  .card-open {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    width: 100%;
    padding: var(--space-2);
    border: none;
    border-radius: var(--radius-lg);
    background: transparent;
    color: inherit;
    text-align: left;
    cursor: pointer;
  }

  .card-open:hover {
    background: var(--surface-2);
  }

  .card-title {
    margin-top: var(--space-2);
    font-weight: var(--weight-medium);
  }

  .card-title,
  .card-sub {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .card-sub {
    color: var(--text-muted);
    font-size: var(--text-sm);
  }

  .card-play {
    position: absolute;
    top: calc(var(--space-2) + 8px);
    right: calc(var(--space-2) + 8px);
    display: grid;
    place-items: center;
    width: 42px;
    height: 42px;
    border: none;
    border-radius: 50%;
    background: var(--accent);
    color: var(--on-accent);
    box-shadow: var(--shadow-1);
    cursor: pointer;
    opacity: 0;
    transform: translateY(4px);
    transition:
      opacity var(--duration-fast) var(--ease-standard),
      transform var(--duration-fast) var(--ease-standard);
  }

  .card:hover .card-play,
  .card-play:focus-visible {
    opacity: 1;
    transform: none;
  }

  .back {
    display: inline-flex;
    align-self: flex-start;
    align-items: center;
    gap: var(--space-1);
    padding: var(--space-1) var(--space-2);
    border: none;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text-secondary);
    cursor: pointer;
  }

  .back:hover {
    background: var(--surface-2);
    color: var(--text-primary);
  }

  .album-head {
    display: flex;
    align-items: flex-end;
    gap: var(--space-5);
  }

  .art :global(.cover) {
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-1);
  }

  .info {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    min-width: 0;
  }

  .kind {
    color: var(--text-muted);
    font-size: var(--text-sm);
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }

  .by {
    color: var(--text-secondary);
  }

  .actions {
    display: flex;
    gap: var(--space-2);
    margin-top: var(--space-2);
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
    border: 1px solid var(--border);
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
