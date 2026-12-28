<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import Icon from "../Icon.svelte";
  import Cover from "../Cover.svelte";
  import Shelf from "./Shelf.svelte";
  import ListBar from "../ListBar.svelte";
  import { untrack } from "svelte";
  import { youtubeMore, youtubePlayRest } from "../../lib/api";
  import { plainSong, youtube } from "../../lib/youtube.svelte";
  import { SongList, type Part } from "../../lib/song-list.svelte";
  import { searchFor } from "../../lib/search.svelte";
  import { likes } from "../../lib/likes.svelte";
  import { playlistOf, playlists } from "../../lib/playlists.svelte";
  import { menu, type MenuEntry } from "../../lib/menu.svelte";
  import { pinEntry, youtubePin } from "../../lib/pins.svelte";
  import { downloads, youtubeId } from "../../lib/downloads.svelte";
  import type { YouTubeBrowse, YouTubeCard, YouTubeItem, YouTubePage, YouTubeShelf, YouTubeSong } from "../../lib/types";

  let {
    page,
    selectedChip = null,
    onchip,
    liked = false,
    browse = null,
  }: {
    page: YouTubePage;
    selectedChip?: string | null;
    /** A filter chip was picked, such as "Relax" on Home. */
    onchip?: (chip: YouTubeBrowse) => void;
    /** This is the list of liked songs: one that stops being liked leaves it. */
    liked?: boolean;
    /** Where the page came from. */
    browse?: YouTubeBrowse | null;
  } = $props();

  let extra = $state<YouTubeShelf[]>([]);
  /** A playlist's songs, to find in, sort and play. They are the page's first shelf. */
  let list = $state.raw<SongList<YouTubeItem> | null>(null);

  function playlistList(): SongList<YouTubeItem> | null {
    const shelf = page.shelves[0];
    if (page.kind !== "playlist" || !page.header || !browse || shelf?.style !== "list") return null;
    if (!shelf.items.length || !shelf.items.every((i) => i.type === "song")) return null;
    const next = (token: string | null): Part<YouTubeItem>["next"] =>
      token === null
        ? null
        : async () => {
            const more = await youtubeMore("browse", token);
            const items = [...more.items, ...more.shelves.flatMap((s) => s.items)].filter((i) => i.type === "song");
            // An empty part ends the list, whatever it says comes after.
            return { items, next: items.length > 0 ? next(more.continuation) : null };
          };
    const songs = (items: YouTubeItem[]): YouTubeSong[] => items.flatMap((i) => (i.type === "song" ? [plainSong(i)] : []));
    const removable = liked;
    return new SongList<YouTubeItem>({
      id: `youtube:${browse.browse_id}`,
      first: { items: shelf.items, next: next(shelf.continuation) },
      total: saidCount(page.header.second_subtitle),
      fields: (i) =>
        i.type === "song"
          ? { title: i.title, artist: i.artist, album: i.album, ms: i.duration_ms }
          : { title: i.title, artist: "", album: null, ms: null },
      hidden: (i) =>
        i.type === "song" && (playlists.isGone(i.set_video_id) || (removable && !likes.of(i.video_id, true))),
      play: (items, start, add) => youtube.play(songs(items), add ? "enqueue" : "play", start),
      rest: (queue, items) => youtubePlayRest(queue, songs(items)),
    });
  }

  /** The number in "1,284 songs • 70 hours". */
  function saidCount(said: string | null): number | null {
    const count = said?.match(/([\d.,]+) (?:songs?|tracks?)\b/);
    return count ? Number(count[1]!.replace(/\D/g, "")) : null;
  }
  let token = $state<string | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let sentinel: HTMLElement | undefined = $state();

  $effect.pre(() => {
    void page;
    extra = [];
    // Not read back from `list`: that would run this again for its own change.
    const mine = untrack(playlistList);
    list = mine;
    // A playlist's list loads the rest of its songs by itself; what the page goes on with is
    // YouTube Music's suggestions below them.
    token = page.continuation;
    error = null;
    return () => mine?.close();
  });

  const shelves = $derived([...page.shelves, ...extra]);
  const header = $derived(page.header);
  // When the page's own picture is missing or dead, its first song stands in.
  const firstSong = $derived.by(() => {
    for (const shelf of page.shelves)
      for (const item of shelf.items) if (item.type === "song") return item.video_id;
    return null;
  });
  /** The songs listed on an album or playlist, which Download saves. */
  const pageSongs = $derived(
    page.kind === "artist"
      ? []
      : [...(list ? list.items : []), ...(list ? [] : shelves.flatMap((s) => s.items))].flatMap((i) =>
          i.type === "song" && !playlists.isGone(i.set_video_id) && !(liked && !likes.of(i.video_id, true)) ? [i] : [],
        ),
  );
  // How many of them are saved, or still saving.
  const pageSaves = $derived(pageSongs.map((song) => downloads.of(youtubeId(song.video_id))));
  const savedCount = $derived(pageSaves.filter((d) => d?.state === "done").length);
  const savingCount = $derived(pageSaves.filter((d) => d?.state === "queued").length);
  const kindLabel: Record<string, string> = { album: "Album", artist: "Artist", playlist: "Playlist" };

  /** The id of the playlist shown, when it is the account's own. */
  const own = $derived(header?.own && browse ? playlistOf(browse.browse_id) : null);
  const title = $derived(browse && header ? playlists.name(browse.browse_id, header.title) : (header?.title ?? ""));
  const renaming = $derived(own !== null && playlists.renaming === own);
  /** The line with the number of songs, less those just taken out. */
  const size = $derived.by(() => {
    const said = header?.second_subtitle ?? null;
    const out = (list?.items ?? []).filter((i) => i.type === "song" && playlists.isGone(i.set_video_id)).length;
    const count = saidCount(said);
    if (!said || !out || count === null) return said;
    const left = Math.max(0, count - out);
    return left === 1 ? t("1 song") : t("{count} songs", { count: left.toLocaleString() });
  });

  async function download() {
    // All of the playlist, not only what has loaded so far.
    if (list && !list.done) await list.all();
    void downloads.youtube(pageSongs);
  }

  let name = $state("");
  function startRename(box: HTMLInputElement) {
    name = title;
    box.value = title;
    box.focus();
    box.select();
  }
  function endRename(save: boolean) {
    if (!own || !renaming) return;
    if (save && name.trim()) void playlists.rename({ id: own, title }, name);
    else playlists.renaming = null;
  }
  // Leaving the page leaves the name as it is.
  $effect(() => () => {
    playlists.renaming = null;
  });

  function options(e: MouseEvent) {
    if (!browse || !header) return;
    const list: MenuEntry[] = [];
    const id = own;
    const dimmed = likes.offline ? t("Playlists need the network") : undefined;
    if (id) list.push({ label: t("Rename"), icon: "pencil", dimmed, run: () => (playlists.renaming = id) });
    const pin = youtubePin({
      kind: "playlist",
      title,
      subtitle: header.subtitle,
      thumbnail: header.thumbnail,
      browse,
      play_playlist_id: header.play_playlist_id,
      explicit: false,
      color: null,
    });
    if (pin) list.push(pinEntry(pin, false));
    if (id) list.push({ label: t("Delete playlist"), icon: "trash", divider: true, dimmed, run: () => (playlists.deleting = { id, title }) });
    menu.show(e, list);
  }

  async function more() {
    if (!token || loading || (list && !list.done)) return;
    loading = true;
    error = null;
    try {
      const next = await youtubeMore("browse", token);
      const added = [...next.shelves];
      if (next.items.length > 0) {
        added.unshift({
          title: null,
          strapline: null,
          style: shelves.at(-1)?.style ?? "list",
          items: next.items,
          more: null,
          continuation: null,
        });
      }
      extra = [...extra, ...added];
      token = next.continuation;
    } catch (e) {
      error = t("Could not load more: {error}", { error: String(e) });
    } finally {
      loading = false;
    }
  }

  // Loads the next part as the end of the page scrolls into view.
  $effect(() => {
    if (!sentinel) return;
    const seen = new IntersectionObserver((entries) => {
      if (entries.some((e) => e.isIntersecting)) void more();
    });
    seen.observe(sentinel);
    return () => seen.disconnect();
  });

  function chipKey(chip: YouTubeCard): string {
    return `${chip.browse.browse_id}:${chip.browse.params ?? ""}`;
  }
</script>

<div class="page screen-stack">
  {#if header}
    <header class="detail-head" class:artist={page.kind === "artist"}>
      {#if header.thumbnail || (firstSong && page.kind !== "artist")}
        <div class="art" class:round={page.kind === "artist"}>
          <Cover
            art={null}
            url={header.thumbnail}
            fallback={firstSong && page.kind !== "artist" ? { video: firstSong } : undefined}
            size="fill"
            round={page.kind === "artist"}
            label={header.title}
          />
        </div>
      {/if}
      <div class="detail-info">
        {#if kindLabel[page.kind]}<span class="kind-label">{t(kindLabel[page.kind]!)}</span>{/if}
        {#if renaming}
          <!-- Enter saves, Esc or going elsewhere with nothing typed puts the old name back. -->
          <input
            class="rename"
            type="text"
            maxlength="150"
            aria-label={t("Name")}
            aria-invalid={!name.trim()}
            use:startRename
            bind:value={name}
            onkeydown={(e) => {
              e.stopPropagation();
              if (e.key === "Enter" && name.trim()) endRename(true);
              else if (e.key === "Escape") endRename(false);
            }}
            onblur={() => endRename(true)}
          />
        {:else}
          <h1>{title}</h1>
        {/if}
        {#if header.artists.length > 0}
          <p class="detail-by">
            {#each header.artists as artist, i (i)}
              {#if i > 0}<span>, </span>{/if}
              {#if artist.browse_id}
                <button class="link" onclick={() => youtube.open({ browse_id: artist.browse_id!, params: null })}
                  >{artist.name}</button
                >
              {:else}
                <span>{artist.name}</span>
              {/if}
            {/each}
          </p>
        {/if}
        {#if header.subtitle}<p class="detail-sub">{header.subtitle}</p>{/if}
        {#if size}<p class="detail-sub">{size}</p>{/if}
        {#if header.description}<p class="description">{header.description}</p>{/if}
        <div class="detail-actions">
          {#if header.play_playlist_id}
            <button class="primary" onclick={() => youtube.playPlaylist(header.play_playlist_id!, "play")}
              ><Icon name="play" size={18} /> {t("Play")}</button
            >
          {/if}
          {#if header.shuffle_playlist_id ?? header.play_playlist_id}
            <button
              class="secondary"
              onclick={() =>
                header.shuffle_playlist_id
                  ? youtube.playPlaylist(header.shuffle_playlist_id, "play")
                  : youtube.playPlaylist(header.play_playlist_id!, "play", true)}
              ><Icon name="shuffle" size={18} /> {t("Shuffle")}</button
            >
          {/if}
          {#if header.radio_playlist_id}
            <button class="secondary" onclick={() => youtube.playPlaylist(header.radio_playlist_id!, "play")}
              ><Icon name="radio" size={18} /> {t("Radio")}</button
            >
          {/if}
          {#if header.play_playlist_id && page.kind !== "artist"}
            <button
              class="secondary"
              title={t("Add to queue")}
              onclick={() => youtube.playPlaylist(header.play_playlist_id!, "enqueue")}
              ><Icon name="plus" size={18} /> {t("Add to queue")}</button
            >
          {/if}
          {#if pageSongs.length > 0}
            {#if savedCount === pageSongs.length && (!list || list.done)}
              <button class="secondary" disabled><Icon name="check" size={18} /> {t("Downloaded")}</button>
            {:else if savingCount > 0}
              <button class="secondary" disabled
                ><Icon name="download" size={18} />
                {t("Downloading {done} of {count}", { done: savedCount, count: pageSongs.length })}</button
              >
            {:else}
              <button class="secondary" onclick={download}
                ><Icon name="download" size={18} /> {t("Download")}</button
              >
            {/if}
          {/if}
          {#if page.kind === "playlist" && browse}
            <button class="secondary" title={t("More")} aria-label={t("More")} aria-haspopup="menu" onclick={options}
              ><Icon name="more" size={18} /></button
            >
          {/if}
        </div>
      </div>
    </header>
  {/if}

  {#if page.chips.length > 0 && onchip}
    <div class="chips" role="tablist">
      {#each page.chips as chip (chipKey(chip))}
        <button
          role="tab"
          aria-selected={selectedChip === chipKey(chip)}
          class:selected={selectedChip === chipKey(chip)}
          onclick={() => onchip(chip.browse)}>{chip.title}</button
        >
      {/each}
    </div>
  {/if}

  {#each shelves as shelf, i (i)}
    {#if list && i === 0}<ListBar {list} onsearch={(q) => searchFor(q)} />{/if}
    <Shelf
      list={i === 0 ? list : null}
      {shelf}
      {liked}
      {own}
      numbered={page.kind === "album"}
      showAlbum={page.kind !== "album"}
    />
  {/each}

  {#if shelves.length === 0 && !token}
    <p class="quiet">{t("Nothing here yet.")}</p>
  {/if}

  {#if error}<p class="error-box" role="alert">{error}</p>{/if}
  {#if token && (!list || list.done)}
    <div class="end" bind:this={sentinel}>
      {#if loading}<span class="spinner" aria-label={t("Loading")}></span>{/if}
    </div>
  {/if}
</div>

<style>
  .art {
    flex: none;
    width: var(--detail-art);
    height: var(--detail-art);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-1);
  }

  .art :global(.cover) {
    border-radius: inherit;
  }

  .art.round {
    border-radius: var(--radius-round);
  }

  .rename {
    width: 100%;
    font-family: var(--font-display);
    font-size: var(--text-2xl);
    font-weight: var(--weight-bold);
  }

  .description {
    color: var(--text-secondary);
    font-size: var(--text-sm);
    max-width: 70ch;
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .chips button {
    padding: var(--space-1) var(--space-4);
    border: var(--border-width) solid var(--border);
    border-radius: var(--radius-pill);
    background: var(--surface-2);
    color: var(--text-primary);
    cursor: pointer;
  }

  .chips button:hover {
    background: var(--surface-3);
  }

  .chips button.selected {
    background: var(--text-primary);
    color: var(--bg);
  }

  .end {
    display: grid;
    place-items: center;
    min-height: 48px;
  }
</style>
