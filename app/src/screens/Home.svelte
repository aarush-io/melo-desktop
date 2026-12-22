<script lang="ts">
  // Home: a greeting and mood chips, the dial, "Jump back in", Quick picks, YouTube Music's
  // shelves, then the listener's own library. It opens on the music played most and gets
  // more general further down.
  import { onMount } from "svelte";
  import Carousel from "../components/Carousel.svelte";
  import Dial from "../components/home/Dial.svelte";
  import Recents from "../components/home/Recents.svelte";
  import Icon from "../components/Icon.svelte";
  import MediaTile from "../components/MediaTile.svelte";
  import Shelf from "../components/youtube/Shelf.svelte";
  import SongRow from "../components/youtube/SongRow.svelte";
  import { libraryAlbums, player } from "../lib/api";
  import { homeFeed } from "../lib/home-feed.svelte";
  import { feedSongs, greeting } from "../lib/home.svelte";
  import { t } from "../lib/i18n.svelte";
  import { nav } from "../lib/nav.svelte";
  import { albumPin, pinEntry, spotifyPin } from "../lib/pins.svelte";
  import { spotify } from "../lib/spotify.svelte";
  import { pages, plainSong, youtube } from "../lib/youtube.svelte";
  import type { Album, SpotifyPlaylist, YouTubeBrowse, YouTubeSong } from "../lib/types";

  // The feed lives in a store, so it stays when Home is left and opened again.
  const page = $derived(homeFeed.page);
  const extra = $derived(homeFeed.extra);
  const base = $derived(homeFeed.base);
  const chip = $derived(homeFeed.chip);
  const loading = $derived(homeFeed.loading);
  const loadingMore = $derived(homeFeed.loadingMore);
  const error = $derived(homeFeed.error);
  let albums = $state<Album[]>([]);
  let sentinel: HTMLElement | undefined = $state();
  let hello = $state(greeting());
  let root: HTMLElement | undefined = $state();

  const load = (target: YouTubeBrowse) => homeFeed.load(target);
  const more = () => homeFeed.more();
  const pickChip = (next: YouTubeBrowse) => homeFeed.pickChip(next);

  // Loads when there is nothing yet, or when the account changes.
  $effect(() => {
    homeFeed.open(youtube.accountChanges);
  });

  // Back where Home was left: the page area keeps one scroll for every screen.
  onMount(() => {
    const box = root?.closest("main");
    if (!box) return;
    const at = homeFeed.scroll;
    let restoring = true;
    requestAnimationFrame(() => {
      box.scrollTo({ top: at });
      restoring = false;
    });
    // Kept as it changes: by the time Home is gone, the page area has already been emptied.
    const keep = () => {
      if (!restoring) homeFeed.scroll = box.scrollTop;
    };
    box.addEventListener("scroll", keep, { passive: true });
    return () => box.removeEventListener("scroll", keep);
  });

  // Spotify playlists for the library shelves, once signed in.
  $effect(() => {
    if (spotify.session.signed_in) void spotify.loadPlaylists();
  });

  onMount(() => {
    libraryAlbums()
      .then((a) => (albums = a))
      .catch(() => {});
    const clock = setInterval(() => (hello = greeting()), 60_000);
    return () => clearInterval(clock);
  });

  // More shelves load as the foot of the page scrolls into view.
  $effect(() => {
    if (!sentinel) return;
    const seen = new IntersectionObserver((entries) => {
      if (entries.some((e) => e.isIntersecting)) void more();
    });
    seen.observe(sentinel);
    return () => seen.disconnect();
  });

  const shelves = $derived(page ? [...page.shelves, ...extra] : []);
  /** The first list of songs, shown as Quick picks in columns. */
  const quick = $derived(shelves.find((s) => s.style === "list" && s.items.length > 0 && s.items.every((i) => i.type === "song")));
  const quickSongs = $derived(
    (quick?.items ?? []).flatMap((i) => (i.type === "song" ? [plainSong(i)] : [])),
  );
  /** YouTube's own Speed Dial shelf is already in the dial. */
  const rest = $derived(shelves.filter((s) => s !== quick && !(s.title && /speed dial/i.test(s.title))));
  const songs = $derived(feedSongs(base));

  function openSpotify(playlist: SpotifyPlaylist) {
    nav.go("library");
    void spotify.openPlaylist(playlist, "library");
  }

  function playQuick(song: YouTubeSong) {
    const start = quickSongs.findIndex((s) => s.video_id === song.video_id);
    void youtube.play(quickSongs, "play", Math.max(0, start));
  }
</script>

<section class="home" bind:this={root}>
  <header class="hello">
    <h1>{hello}</h1>
    <div class="chips" role="toolbar" aria-label={t("Moods")}>
      <button class="chip" onclick={() => youtube.open(pages.moods)}>{t("Moods & genres")}</button>
      {#each page?.chips ?? [] as c (c.browse.browse_id + ":" + (c.browse.params ?? ""))}
        <button
          class="chip"
          class:on={chip?.browse_id === c.browse.browse_id && chip?.params === c.browse.params}
          aria-pressed={chip?.browse_id === c.browse.browse_id && chip?.params === c.browse.params}
          onclick={() => pickChip(c.browse)}>{c.title}</button
        >
      {/each}
    </div>
  </header>

  {#if !youtube.session.signed_in && !spotify.session.signed_in}
    <p class="signed-out">
      <span>{t("Sign in to YouTube Music or connect Spotify for a Home of your own.")}</span>
      <button class="secondary" onclick={() => nav.go("settings")}>{t("Accounts and settings")}</button>
    </p>
  {/if}

  <!-- Home's first page often fills only a few tiles; the next batch, loading right after,
       brings the rest, so the empty places keep their shape until then. -->
  <Dial shelves={base} {songs} loading={chip === null && (loading || loadingMore)} />

  <Recents />

  {#if error}
    <p class="error-box" role="alert">
      {error}
      <button class="secondary" onclick={() => load(chip ?? pages.home)}>{t("Try again")}</button>
    </p>
  {/if}

  <div class="feed" class:dim={loading && page !== null}>
    {#if quick && quickSongs.length > 0}
      <Carousel title={quick.title} badge="YouTube Music" rows={4} column="max(360px, calc((100% - 12px) / 2))">
        {#snippet actions()}
          <button class="secondary small" onclick={() => void youtube.play(quickSongs, "play")}>{t("Play all")}</button>
        {/snippet}
        {#each quickSongs as song (song.video_id)}
          <SongRow {song} showAlbum={false} onplay={() => playQuick(song)} />
        {/each}
      </Carousel>
    {/if}

    {#if page === null && loading}
      {#each [0, 1] as i (i)}
        <div class="skeleton" aria-hidden="true">
          <span class="bar"></span>
          <div class="covers">
            {#each { length: 8 } as _, j (j)}<span></span>{/each}
          </div>
        </div>
      {/each}
    {/if}

    {#each rest as shelf, i (i)}
      <Shelf {shelf} badge="YouTube Music" />
    {/each}

    {#if spotify.session.signed_in && spotify.playlists && spotify.playlists.length > 0}
      <Carousel title={t("Your Spotify playlists")} badge="Spotify" onall={() => nav.go("library")}>
        {#each spotify.playlists as playlist (playlist.uri)}
          <MediaTile
            title={playlist.name}
            subtitle={playlist.owner}
            url={playlist.cover}
            onopen={() => openSpotify(playlist)}
            onplay={() => spotify.playPlaylist(playlist)}
            menu={() => [
              { label: t("Play"), icon: "play", run: () => void spotify.playPlaylist(playlist) },
              { label: t("Open"), icon: "forward", run: () => openSpotify(playlist) },
              pinEntry(spotifyPin(playlist)),
            ]}
          />
        {/each}
      </Carousel>
    {/if}

    {#if albums.length > 0}
      <Carousel title={t("On this computer")} onall={() => nav.go("library")}>
        {#each albums.slice(0, 30) as album (album.id)}
          <MediaTile
            title={album.title}
            subtitle={album.artist}
            art={album.art}
            onopen={() => nav.go("library")}
            onplay={() => void player.playAlbum(album.id, 0)}
            menu={() => [
              { label: t("Play"), icon: "play", run: () => void player.playAlbum(album.id, 0) },
              pinEntry(albumPin(album)),
            ]}
          />
        {/each}
      </Carousel>
    {/if}
  </div>

  <span class="sentinel" bind:this={sentinel}></span>
  {#if loadingMore}<div class="more"><span class="spinner" aria-label={t("Loading")}></span></div>{/if}

  <footer>
    <button class="customize" onclick={() => nav.go("settings")}><Icon name="sliders" size={16} /> {t("Customize Home")}</button>
  </footer>
</section>

<style>
  .home {
    display: flex;
    flex-direction: column;
    gap: var(--section-gap);
    padding-top: var(--space-3);
  }

  .hello {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  h1 {
    margin: 0;
    font-family: var(--font-display);
    font-size: 2.5rem;
    font-weight: var(--weight-bold);
    letter-spacing: -0.02em;
    line-height: 1.1;
  }

  .chips {
    display: flex;
    gap: var(--space-2);
    overflow-x: auto;
    scrollbar-width: none;
  }

  .chip {
    flex: none;
    padding: 6px var(--space-4);
    border: none;
    border-radius: var(--radius-pill);
    background: var(--surface-2);
    color: var(--text-primary);
    font-weight: var(--weight-medium);
    cursor: pointer;
  }

  .chip:hover {
    background: var(--surface-3);
  }

  .chip.on {
    background: var(--selected-bg);
    color: var(--on-selected);
  }

  .signed-out {
    display: flex;
    align-items: center;
    gap: var(--space-4);
    margin: calc(-1 * var(--space-4)) 0 0;
    padding: var(--space-3) var(--space-4);
    border-radius: var(--radius-card);
    background: var(--surface-2);
    color: var(--text-secondary);
  }

  .signed-out span {
    flex: 1;
  }

  .feed {
    display: flex;
    flex-direction: column;
    gap: var(--section-gap);
    transition: opacity var(--duration-fast) var(--ease-standard);
  }

  .feed.dim {
    opacity: 0.6;
  }

  .small {
    padding: 6px var(--space-4);
    font-size: var(--text-sm);
  }

  .skeleton {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .skeleton .bar {
    width: 200px;
    height: 24px;
    border-radius: var(--radius-sm);
    background: linear-gradient(
        100deg,
        transparent 30%,
        color-mix(in srgb, var(--text-primary) 7%, transparent) 50%,
        transparent 70%
      )
      var(--surface-2);
    background-size: 250% 100%;
    animation: shimmer 1.4s ease-in-out infinite;
  }

  .covers {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: 168px;
    gap: var(--space-3);
    overflow: hidden;
  }

  .covers span {
    aspect-ratio: 1;
    border-radius: var(--radius-md);
    background: linear-gradient(
        100deg,
        transparent 30%,
        color-mix(in srgb, var(--text-primary) 7%, transparent) 50%,
        transparent 70%
      )
      var(--surface-2);
    background-size: 250% 100%;
    animation: shimmer 1.4s ease-in-out infinite;
  }

  @keyframes shimmer {
    from {
      background-position: 120% 0;
    }
    to {
      background-position: -120% 0;
    }
  }

  :global(:root[data-motion="off"]) .skeleton :is(.bar, .covers span) {
    animation: none;
  }

  @media (prefers-reduced-motion: reduce) {
    .skeleton :is(.bar, .covers span) {
      animation: none;
    }
  }

  .sentinel {
    height: 1px;
  }

  .more {
    display: grid;
    place-items: center;
  }

  footer {
    display: flex;
    justify-content: center;
    padding: var(--space-4) 0 var(--space-6);
  }

  .customize {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-4);
    border: var(--border-width) solid var(--border);
    border-radius: var(--radius-pill);
    background: transparent;
    color: var(--text-secondary);
    cursor: pointer;
  }

  .customize:hover {
    background: var(--surface-2);
    color: var(--text-primary);
  }

  .error-box button {
    margin-left: auto;
  }
</style>
