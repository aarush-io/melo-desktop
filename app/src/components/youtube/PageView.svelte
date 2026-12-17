<script lang="ts">
  import Icon from "../Icon.svelte";
  import Shelf from "./Shelf.svelte";
  import { youtubeMore } from "../../lib/api";
  import { youtube } from "../../lib/youtube.svelte";
  import type { YouTubeBrowse, YouTubeCard, YouTubePage, YouTubeShelf } from "../../lib/types";

  let {
    page,
    selectedChip = null,
    onchip,
  }: {
    page: YouTubePage;
    selectedChip?: string | null;
    /** A filter chip was picked, such as "Relax" on Home. */
    onchip?: (chip: YouTubeBrowse) => void;
  } = $props();

  let extra = $state<YouTubeShelf[]>([]);
  let token = $state<string | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let sentinel: HTMLElement | undefined = $state();
  let artFailed = $state(false);

  $effect.pre(() => {
    void page;
    extra = [];
    token = page.continuation;
    error = null;
    artFailed = false;
  });

  const shelves = $derived([...page.shelves, ...extra]);
  const header = $derived(page.header);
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
      error = `Could not load more: ${String(e)}`;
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

<div class="page">
  {#if header}
    <header class="head" class:artist={page.kind === "artist"}>
      {#if header.thumbnail && !artFailed}
        <img
          onerror={() => (artFailed = true)}
          class="art"
          class:round={page.kind === "artist"}
          src={header.thumbnail}
          alt=""
          referrerpolicy="no-referrer"
        />
      {/if}
      <div class="info">
        {#if kindLabel[page.kind]}<span class="kind">{kindLabel[page.kind]}</span>{/if}
        <h1>{header.title}</h1>
        {#if header.artists.length > 0}
          <p class="by">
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
        {#if header.subtitle}<p class="sub">{header.subtitle}</p>{/if}
        {#if header.second_subtitle}<p class="sub">{header.second_subtitle}</p>{/if}
        {#if header.description}<p class="description">{header.description}</p>{/if}
        <div class="actions">
          {#if header.play_playlist_id}
            <button class="primary" onclick={() => youtube.playPlaylist(header.play_playlist_id!, "play")}
              ><Icon name="play" size={18} /> Play</button
            >
          {/if}
          {#if header.shuffle_playlist_id ?? header.play_playlist_id}
            <button
              class="secondary"
              onclick={() =>
                header.shuffle_playlist_id
                  ? youtube.playPlaylist(header.shuffle_playlist_id, "play")
                  : youtube.playPlaylist(header.play_playlist_id!, "play", true)}
              ><Icon name="shuffle" size={18} /> Shuffle</button
            >
          {/if}
          {#if header.radio_playlist_id}
            <button class="secondary" onclick={() => youtube.playPlaylist(header.radio_playlist_id!, "play")}
              ><Icon name="radio" size={18} /> Radio</button
            >
          {/if}
          {#if header.play_playlist_id && page.kind !== "artist"}
            <button
              class="secondary"
              title="Add to queue"
              onclick={() => youtube.playPlaylist(header.play_playlist_id!, "enqueue")}
              ><Icon name="plus" size={18} /> Add to queue</button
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
    <Shelf
      {shelf}
      numbered={page.kind === "album"}
      showAlbum={page.kind !== "album"}
    />
  {/each}

  {#if shelves.length === 0 && !token}
    <p class="quiet">Nothing here yet.</p>
  {/if}

  {#if error}<p class="error-box" role="alert">{error}</p>{/if}
  {#if token}
    <div class="end" bind:this={sentinel}>
      {#if loading}<span class="spinner" aria-label="Loading"></span>{/if}
    </div>
  {/if}
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
  }

  .head {
    display: flex;
    align-items: flex-end;
    gap: var(--space-5);
  }

  .art {
    flex: none;
    width: 200px;
    height: 200px;
    object-fit: cover;
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-1);
  }

  .art.round {
    border-radius: 50%;
  }

  .info {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    min-width: 0;
  }

  .kind {
    color: var(--text-muted);
    font-size: var(--text-sm);
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }

  h1 {
    font-size: var(--text-2xl);
  }

  p {
    margin: 0;
  }

  .by {
    color: var(--text-primary);
    font-weight: var(--weight-medium);
  }

  .sub {
    color: var(--text-secondary);
    font-size: var(--text-sm);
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

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin-top: var(--space-3);
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .chips button {
    padding: var(--space-1) var(--space-4);
    border: 1px solid var(--border);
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
