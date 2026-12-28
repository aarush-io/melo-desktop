<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import Icon from "../Icon.svelte";
  import Cover from "../Cover.svelte";
  import { duration } from "../../lib/format";
  import { playerStore } from "../../lib/player.svelte";
  import { youtube } from "../../lib/youtube.svelte";
  import { downloads, youtubeId } from "../../lib/downloads.svelte";
  import Heart from "../Heart.svelte";
  import { likes, type Likeable } from "../../lib/likes.svelte";
  import { playlists } from "../../lib/playlists.svelte";
  import { copy, menu, type MenuEntry } from "../../lib/menu.svelte";
  import type { YouTubeSong } from "../../lib/types";

  let {
    song,
    number = null,
    showArt = true,
    showAlbum = true,
    onplay,
    playing = undefined,
    onplaynext = undefined,
    onenqueue = undefined,
    onradio = undefined,
    saveId = undefined,
    ondownload = undefined,
    likeId = undefined,
    onunlike = undefined,
    onremove = undefined,
  }: {
    song: YouTubeSong;
    /** Shown in place of the cover, as on an album. */
    number?: number | null;
    showArt?: boolean;
    showAlbum?: boolean;
    /** Plays the song with the rest of its list after it. */
    onplay: () => void;
    /** Whether this is the song playing, for rows that don't stand for a YouTube song. */
    playing?: boolean;
    /** Replace the YouTube Music actions, for rows that stand for another service's songs. */
    onplaynext?: () => void;
    onenqueue?: () => void;
    /** null hides the radio button. */
    onradio?: (() => void) | null;
    /** The Melo id its download is kept under, for rows that stand for another service's songs. */
    saveId?: string;
    /** null hides the download button. */
    ondownload?: (() => void) | null;
    /** The YouTube Music song to like, for rows with their own actions. */
    likeId?: string | null;
    /** Takes the like away in place of the heart's plain change. */
    onunlike?: () => void;
    /** Takes the song out of the playlist it is listed in, for the account's own. */
    onremove?: () => void;
  } = $props();

  const heart = $derived.by((): Likeable | null => {
    const id = likeId === undefined ? (onplaynext ? null : song.video_id) : likeId;
    return id ? { id, title: song.title } : null;
  });
  const liked = $derived(heart !== null && likes.of(heart.id, song.liked));

  const now = $derived(playing ?? playerStore.state.track?.video_id === song.video_id);
  const fetching = $derived(song.video_id in youtube.progress);
  const progress = $derived(youtube.progress[song.video_id]);
  const saved = $derived(downloads.of(saveId ?? youtubeId(song.video_id)));
  const saving = $derived(saved?.state === "queued");
  const saveProgress = $derived(saved ? downloads.progress[saved.id] : undefined);

  // One click plays, as everywhere in Melo; clicks on the artist and album links inside the
  // row open their pages instead.
  function onclick(e: MouseEvent) {
    if ((e.target as HTMLElement).closest("button, a")) return;
    onplay();
  }

  function playNext() {
    if (onplaynext) onplaynext();
    else void youtube.play([song], "play_next");
  }

  function enqueue() {
    if (onenqueue) onenqueue();
    else void youtube.play([song], "enqueue");
  }

  function entries(): MenuEntry[] {
    const list: MenuEntry[] = [
      { label: t("Play"), icon: "play", run: onplay },
      { label: t("Play next"), icon: "playNext", run: playNext },
      { label: t("Add to queue"), icon: "plus", run: enqueue },
    ];
    if (onradio !== null) {
      list.push({ label: t("Start a radio from this song"), icon: "radio", run: onradio ?? (() => void youtube.radio(song)) });
    }
    if (ondownload !== null && saved?.state !== "done" && !saving) {
      list.push({ label: t("Download"), icon: "download", run: ondownload ?? (() => void downloads.youtube([song])) });
    }
    const like = likes.entry(heart, song.liked);
    if (liked && onunlike) like.run = onunlike;
    list.push(like, playlists.entry(heart));
    if (onremove) list.push({ label: t("Remove from this playlist"), icon: "close", dimmed: likes.offline ? t("Playlists need the network") : undefined, run: onremove });
    const artist = song.artists.find((a) => a.browse_id);
    if (artist?.browse_id) {
      const id = artist.browse_id;
      list.push({ label: t("Go to artist"), icon: "user", divider: true, run: () => youtube.open({ browse_id: id, params: null }) });
    }
    if (song.album_id) {
      const id = song.album_id;
      list.push({ label: t("Go to album"), icon: "library", divider: !artist, run: () => youtube.open({ browse_id: id, params: null }) });
    }
    // Rows standing for another service's songs bring their own actions and have no
    // YouTube Music link.
    if (!onplaynext) {
      list.push({
        label: t("Copy link"),
        icon: "link",
        divider: true,
        run: () => copy(`https://music.youtube.com/watch?v=${song.video_id}`),
      });
    }
    return list;
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Enter") {
      e.preventDefault();
      onplay();
    } else if (e.key === "Delete" && onremove && !likes.offline) {
      e.preventDefault();
      onremove();
    }
  }
</script>

<div class="row" class:now role="group" oncontextmenu={(e) => menu.show(e, entries())}>
  <div
    class="main"
    role="button"
    tabindex="0"
    {onclick}
    {onkeydown}
    title={t("Play")}
  >
    {#if number != null}
      <span class="number">{number}</span>
    {:else if showArt}
      <span class="thumb">
        <Cover art={null} url={song.thumbnail} fallback={{ video: song.video_id }} size={44} />
        {#if fetching}
          <span class="thumb-busy">
            {progress == null ? "…" : `${Math.round(progress * 100)}%`}
          </span>
        {/if}
      </span>
    {/if}
    <span class="meta">
      <span class="title">
        {song.title}
        {#if song.explicit}<span class="explicit" title={t("Explicit")}>{t("E")}</span>{/if}
      </span>
      <span class="artist">
        {#if song.artists.length > 0}
          {#each song.artists as artist, i (i)}
            {#if i > 0}<span>{i === song.artists.length - 1 ? " & " : ", "}</span>{/if}
            {#if artist.browse_id}
              <button
                class="link"
                tabindex="-1"
                onclick={() => youtube.open({ browse_id: artist.browse_id!, params: null })}
                >{artist.name}</button
              >
            {:else}
              <span>{artist.name}</span>
            {/if}
          {/each}
        {:else}
          {song.artist}
        {/if}
      </span>
    </span>
    {#if showAlbum}
      <span class="album">
        {#if song.album && song.album_id}
          <button
            class="link"
            tabindex="-1"
            onclick={() => youtube.open({ browse_id: song.album_id!, params: null })}
            >{song.album}</button
          >
        {:else}
          {song.album ?? ""}
        {/if}
      </span>
    {/if}
    {#if saved?.state === "done" && ondownload !== null}
      <span class="saved-mark" title={t("Downloaded")}><Icon name="download" size={14} /></span>
    {/if}
    <span class="time">{song.duration_ms ? duration(song.duration_ms) : ""}</span>
  </div>
  <span class="row-heart" class:liked>
    <Heart song={heart} title={song.title} said={song.liked} onclick={liked ? onunlike : undefined} />
  </span>
  <span class="actions">
    <button title={t("Play")} onclick={onplay}><Icon name="play" size={16} /></button>
    <button title={t("Play next")} onclick={playNext}
      ><Icon name="playNext" size={18} /></button
    >
    <button title={t("Add to queue")} onclick={enqueue}
      ><Icon name="plus" size={18} /></button
    >
    {#if ondownload === null}
      <!-- This kind of song can't be downloaded. -->
    {:else if saved?.state === "done"}
      <button title={t("Downloaded. Click to remove")} onclick={() => downloads.remove(saved.id)}
        ><Icon name="check" size={18} /></button
      >
    {:else if saving}
      <button class="pct" title={t("Downloading")} disabled
        >{saveProgress == null ? "…" : `${Math.round(saveProgress * 100)}%`}</button
      >
    {:else}
      <button
        title={saved?.state === "failed" ? t("Download failed: {error}. Click to try again", { error: saved.error ?? "" }) : t("Download")}
        onclick={ondownload ?? (() => downloads.youtube([song]))}><Icon name="download" size={18} /></button
      >
    {/if}
    {#if onradio !== null}
      <button title={t("Start a radio from this song")} onclick={onradio ?? (() => youtube.radio(song))}
        ><Icon name="radio" size={18} /></button
      >
    {/if}
  </span>
</div>

<style>
  .row {
    user-select: none;
    display: flex;
    align-items: center;
    border-radius: var(--radius-md);
  }

  .row:hover,
  .row:focus-within {
    background: var(--surface-2);
  }

  /* The song playing stands out by its row and weight, not by the accent colour, which
     can fade into a bright cover behind Glass. */
  .row.now {
    background: var(--surface-3);
  }

  .row.now .title {
    color: var(--text-primary);
    font-weight: var(--weight-bold);
  }

  button {
    border: none;
    background: transparent;
    color: inherit;
    cursor: pointer;
  }

  .main {
    cursor: default;
    flex: 1;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
    min-width: 0;
    text-align: left;
  }

  .number {
    flex: none;
    width: 28px;
    text-align: right;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }

  .thumb {
    position: relative;
    flex: none;
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    border-radius: var(--radius-sm);
    overflow: hidden;
    background: var(--surface-3);
    color: var(--text-muted);
  }


  .thumb-busy {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    background: var(--art-scrim-strong);
    color: var(--on-art);
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    font-variant-numeric: tabular-nums;
  }

  .meta {
    flex: 2;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .title,
  .artist,
  .album {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .title {
    font-weight: var(--weight-medium);
  }

  .explicit {
    display: inline-grid;
    place-items: center;
    width: 16px;
    height: 16px;
    margin-left: var(--space-1);
    border-radius: var(--radius-bar);
    background: var(--surface-3);
    color: var(--text-secondary);
    font-size: 10px;
    font-weight: var(--weight-bold);
    vertical-align: 2px;
  }

  .artist,
  .album,
  .time {
    color: var(--text-muted);
    font-size: var(--text-sm);
  }

  .row.now .artist,
  .row.now .album,
  .row.now .time {
    color: var(--text-secondary);
  }

  .album {
    flex: 1.4;
    min-width: 0;
  }

  .main .link {
    padding: 0;
    font-size: inherit;
    color: inherit;
  }

  .main .link:hover {
    text-decoration: underline;
    color: var(--text-primary);
  }

  .time {
    font-variant-numeric: tabular-nums;
  }

  .saved-mark {
    display: grid;
    flex: none;
    color: var(--accent);
  }

  /* A filled heart always shows; an empty one only when the row is pointed at or focused. */
  .row-heart {
    color: var(--text-secondary);
    visibility: hidden;
  }

  .row-heart.liked {
    color: var(--text-primary);
  }

  .row-heart.liked,
  .row:hover .row-heart,
  .row:focus-within .row-heart {
    visibility: visible;
  }

  .actions {
    display: flex;
    gap: var(--space-1);
    padding-right: var(--space-2);
    visibility: hidden;
  }

  .row:hover .actions,
  .row:focus-within .actions {
    visibility: visible;
  }

  .actions button {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: var(--radius-pill);
    color: var(--text-secondary);
  }

  .actions .pct {
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
    cursor: default;
  }

  .actions button:hover {
    background: var(--surface-3);
    color: var(--text-primary);
  }
</style>
