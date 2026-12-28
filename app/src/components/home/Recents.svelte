<script lang="ts">
  // "Jump back in" on Home: Liked songs as a card, then the last songs played, from any
  // service, as pills that play with one click.
  import { onMount } from "svelte";
  import { onPlaysChanged, player, recentPlays, youtubePlayId } from "../../lib/api";
  import { t } from "../../lib/i18n.svelte";
  import { menu, type MenuEntry } from "../../lib/menu.svelte";
  import { nav } from "../../lib/nav.svelte";
  import { pages, youtube } from "../../lib/youtube.svelte";
  import type { Play, Track } from "../../lib/types";
  import Cover from "../Cover.svelte";
  import { songFallback } from "../../lib/cover-fallback";
  import Icon from "../Icon.svelte";

  let plays = $state<Play[]>([]);

  async function load() {
    plays = await recentPlays(8).catch(() => []);
  }

  onMount(() => {
    void load();
    const stop = onPlaysChanged(() => void load());
    return () => void stop.then((u) => u());
  });

  const signedIn = $derived(youtube.session.signed_in);

  /** How a song from the log plays again: by its YouTube id, or from this computer. */
  function playable(track: Track): (() => void) | null {
    if (track.video_id) {
      const id = track.video_id;
      return () => void youtubePlayId(id).catch((e) => (youtube.error = String(e)));
    }
    if (!track.spotify_uri && !track.addon && track.id > 0) {
      const id = track.id;
      return () => void player.playTracks([id], 0).catch((e) => (youtube.error = String(e)));
    }
    return null;
  }

  function entries(track: Track): MenuEntry[] {
    const list: MenuEntry[] = [];
    const play = playable(track);
    if (play) list.push({ label: t("Play"), icon: "play", run: play });
    if (track.video_id) {
      const id = track.video_id;
      list.push({
        label: t("Start a radio from this song"),
        icon: "radio",
        run: () =>
          void youtube.radio({
            video_id: id,
            title: track.title,
            artist: track.artist,
            artists: [],
            album: track.album,
            album_id: null,
            duration_ms: track.duration_ms,
            thumbnail: track.art_url ?? null,
            explicit: false,
            set_video_id: null,
            liked: null,
          }),
      });
    }
    return list;
  }
</script>

{#if signedIn || plays.length > 0}
  <section class="recents">
    <header>
      <h2>{t("Jump back in")}</h2>
      {#if signedIn}
        <button class="text-link" onclick={() => youtube.open(pages.history)}>{t("See all history")}</button>
      {/if}
    </header>
    <div class="layout" class:solo={!signedIn}>
      {#if signedIn}
        <div class="liked">
          <div class="liked-top">
            <span class="heart"><Icon name="heart" size={22} /></span>
            <span class="stack">
              {#each plays.slice(0, 3) as p (p.key)}
                <Cover art={p.item.art} url={p.item.art_url} fallback={songFallback(p.item)} size={40} label="" />
              {/each}
            </span>
          </div>
          <div class="liked-bottom">
            <button class="liked-open" onclick={() => youtube.open(pages.likedSongs)}>
              <span class="liked-title">{t("Liked songs")}</span>
              <span class="liked-sub">{t("Your likes on YouTube Music")}</span>
            </button>
            <button class="big-play" title={t("Play {title}", { title: t("Liked songs") })} onclick={() => void youtube.playPlaylist("LM", "play")}
              ><Icon name="play" size={22} /></button
            >
          </div>
        </div>
      {/if}
      {#if plays.length > 0}
        <div class="pills">
          {#each plays as p (p.key)}
            {@const play = playable(p.item)}
            <button
              class="pill"
              disabled={!play}
              title={`${p.item.title} · ${p.item.artist}`}
              onclick={() => play?.()}
              oncontextmenu={(e) => menu.show(e, entries(p.item))}
            >
              <Cover art={p.item.art} url={p.item.art_url} fallback={songFallback(p.item)} size={48} label="" />
              <span class="meta">
                <span class="title">{p.item.title}</span>
                <span class="sub">{p.item.artist}</span>
              </span>
              {#if play}<span class="pill-play"><Icon name="play" size={16} /></span>{/if}
            </button>
          {/each}
        </div>
      {:else}
        <p class="hint">{t("Songs you play show up here.")}</p>
      {/if}
    </div>
  </section>
{/if}

<style>
  .recents {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  header {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  h2 {
    flex: 1;
    margin: 0;
    font-size: var(--text-xl);
  }

  .text-link {
    padding: var(--space-1) var(--space-2);
    border: none;
    background: transparent;
    color: var(--text-secondary);
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    cursor: pointer;
  }

  .text-link:hover {
    color: var(--text-primary);
    text-decoration: underline;
  }

  .layout {
    display: grid;
    grid-template-columns: 300px minmax(0, 1fr);
    gap: var(--space-4);
    align-items: start;
  }

  .layout.solo {
    grid-template-columns: minmax(0, 1fr);
  }

  .liked {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: var(--space-4);
    min-height: 140px;
    padding: var(--space-4) var(--space-5);
    border-radius: var(--radius-card);
    background: var(--surface-2);
  }

  .liked-top,
  .liked-bottom {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
  }

  .heart {
    color: var(--text-primary);
  }

  .stack {
    display: flex;
    gap: var(--space-1);
  }

  .stack :global(.cover) {
    border-radius: var(--radius-art);
  }

  .liked-open {
    display: flex;
    flex-direction: column;
    min-width: 0;
    padding: 0;
    border: none;
    background: transparent;
    color: inherit;
    text-align: left;
    cursor: pointer;
  }

  .liked-title {
    font-size: var(--text-xl);
    font-weight: var(--weight-bold);
  }

  .liked-sub {
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .big-play {
    display: grid;
    place-items: center;
    flex: none;
    width: 48px;
    height: 48px;
    padding: 0;
    border: none;
    border-radius: var(--radius-round);
    background: var(--selected-bg);
    color: var(--on-selected);
    cursor: pointer;
  }

  .pills {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: var(--space-2) var(--space-3);
  }

  .pill {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    min-width: 0;
    padding: 0 var(--space-3) 0 0;
    border: none;
    border-radius: var(--radius-md);
    background: var(--surface-2);
    color: inherit;
    text-align: left;
    overflow: hidden;
    cursor: pointer;
  }

  .pill:hover:not(:disabled) {
    background: var(--surface-3);
  }

  .pill:disabled {
    cursor: default;
  }

  .pill :global(.cover) {
    border-radius: 0;
  }

  .meta {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .title,
  .sub {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .title {
    font-weight: var(--weight-medium);
  }

  .sub {
    color: var(--text-muted);
    font-size: var(--text-sm);
  }

  .pill-play {
    display: grid;
    place-items: center;
    flex: none;
    width: 30px;
    height: 30px;
    border-radius: var(--radius-round);
    background: var(--selected-bg);
    color: var(--on-selected);
    opacity: 0;
    transition: opacity var(--duration-fast) var(--ease-standard);
  }

  .pill:hover .pill-play,
  .pill:focus-visible .pill-play {
    opacity: 1;
  }

  .hint {
    margin: 0;
    color: var(--text-muted);
  }
</style>
