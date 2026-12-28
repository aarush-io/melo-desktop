<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import Icon from "../Icon.svelte";
  import Cover from "../Cover.svelte";
  import Shelf from "./Shelf.svelte";
  import { youtubeMore } from "../../lib/api";
  import { youtube } from "../../lib/youtube.svelte";
  import { likes } from "../../lib/likes.svelte";
  import { downloads, youtubeId } from "../../lib/downloads.svelte";
  import type { YouTubeBrowse, YouTubeCard, YouTubePage, YouTubeShelf } from "../../lib/types";

  let {
    page,
    selectedChip = null,
    onchip,
    liked = false,
  }: {
    page: YouTubePage;
    selectedChip?: string | null;
    /** A filter chip was picked, such as "Relax" on Home. */
    onchip?: (chip: YouTubeBrowse) => void;
    /** This is the list of liked songs: one that stops being liked leaves it. */
    liked?: boolean;
  } = $props();

  let extra = $state<YouTubeShelf[]>([]);
  let token = $state<string | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let sentinel: HTMLElement | undefined = $state();

  $effect.pre(() => {
    void page;
    extra = [];
    token = page.continuation;
    error = null;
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
      : shelves.flatMap((s) => s.items.flatMap((i) => (i.type === "song" && !(liked && !likes.of(i.video_id, true)) ? [i] : []))),
  );
  // How many of them are saved, or still saving.
  const pageSaves = $derived(pageSongs.map((song) => downloads.of(youtubeId(song.video_id))));
  const savedCount = $derived(pageSaves.filter((d) => d?.state === "done").length);
  const savingCount = $derived(pageSaves.filter((d) => d?.state === "queued").length);
  const kindLabel: Record<string, string> = { album: "Album", artist: "Artist", playlist: "Playlist" };

  async function more() {
    if (!token || loading) return;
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
        <h1>{header.title}</h1>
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
        {#if header.second_subtitle}<p class="detail-sub">{header.second_subtitle}</p>{/if}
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
            {#if savedCount === pageSongs.length}
              <button class="secondary" disabled><Icon name="check" size={18} /> {t("Downloaded")}</button>
            {:else if savingCount > 0}
              <button class="secondary" disabled
                ><Icon name="download" size={18} />
                {t("Downloading {done} of {count}", { done: savedCount, count: pageSongs.length })}</button
              >
            {:else}
              <button class="secondary" onclick={() => downloads.youtube(pageSongs)}
                ><Icon name="download" size={18} /> {t("Download")}</button
              >
            {/if}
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
    <Shelf
      {shelf}
      {liked}
      numbered={page.kind === "album"}
      showAlbum={page.kind !== "album"}
    />
  {/each}

  {#if shelves.length === 0 && !token}
    <p class="quiet">{t("Nothing here yet.")}</p>
  {/if}

  {#if error}<p class="error-box" role="alert">{error}</p>{/if}
  {#if token}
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
