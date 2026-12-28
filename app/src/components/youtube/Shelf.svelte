<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import Carousel from "../Carousel.svelte";
  import CardRow from "./CardRow.svelte";
  import Icon from "../Icon.svelte";
  import SongRow from "./SongRow.svelte";
  import SongRows from "../SongRows.svelte";
  import Tile from "./Tile.svelte";
  import { youtubeMore } from "../../lib/api";
  import { likes } from "../../lib/likes.svelte";
  import { playlists } from "../../lib/playlists.svelte";
  import type { SongList } from "../../lib/song-list.svelte";
  import { plainSong, youtube } from "../../lib/youtube.svelte";
  import type { YouTubeCard, YouTubeItem, YouTubeShelf, YouTubeSong } from "../../lib/types";

  let {
    shelf,
    numbered = false,
    showAlbum = true,
    heading = true,
    badge = null,
    liked = false,
    own = null,
    list = null,
  }: {
    shelf: YouTubeShelf;
    /** Number the songs, as on an album. */
    numbered?: boolean;
    showAlbum?: boolean;
    heading?: boolean;
    /** Where the shelf comes from, shown by its title. */
    badge?: string | null;
    /** Part of the list of liked songs: one that stops being liked leaves it. */
    liked?: boolean;
    /** The id of the account's own playlist this lists, whose songs can be taken out. */
    own?: string | null;
    /** A playlist's songs, which load, sort and play through their own list. */
    list?: SongList<YouTubeItem> | null;
  } = $props();

  // Items loaded with "Show more" are added here, so the page's own copy stays as it came.
  let extra = $state<YouTubeItem[]>([]);
  let token = $state<string | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);

  $effect.pre(() => {
    // A new shelf starts again.
    void shelf;
    extra = [];
    token = list ? null : shelf.continuation;
    error = null;
  });

  const items = $derived(
    list
      ? list.shown
      : [...shelf.items, ...extra].filter((i) => i.type === "song" || !playlists.isDeleted(i.browse.browse_id)),
  );
  const songs = $derived<YouTubeSong[]>(
    items.filter((i): i is YouTubeItem & { type: "song" } => i.type === "song").map(plainSong),
  );
  const moods = $derived(
    items.length > 0 && items.every((i) => i.type === "card" && i.kind === "category"),
  );

  /** Plays from the item at `at`. By its place, as a song can be listed twice. */
  function playFrom(at: number) {
    if (list) return void list.playFrom(at);
    const start = items.slice(0, at).filter((i) => i.type === "song").length;
    void youtube.play(songs, "play", start);
  }

  async function more() {
    if (!token || loading) return;
    loading = true;
    error = null;
    try {
      const next = await youtubeMore("browse", token);
      extra = [...extra, ...next.items, ...next.shelves.flatMap((s) => s.items)];
      token = next.continuation;
    } catch (e) {
      error = t("Could not load more: {error}", { error: String(e) });
    } finally {
      loading = false;
    }
  }

  function colour(card: YouTubeCard): string {
    if (card.color == null) return "var(--accent)";
    return `#${(card.color & 0xffffff).toString(16).padStart(6, "0")}`;
  }
</script>

{#if shelf.style === "carousel" && !moods}
  <Carousel
    title={heading ? shelf.title : null}
    strapline={heading ? shelf.strapline : null}
    {badge}
    onall={heading && shelf.more ? () => youtube.open(shelf.more!) : undefined}
  >
    {#each items as item, i (i)}
      <Tile {item} onplay={item.type === "song" ? () => playFrom(i) : undefined} />
    {/each}
  </Carousel>
{:else}
<section class="shelf">
  {#if heading && (shelf.title || shelf.more)}
    <header>
      <div class="titles">
        {#if shelf.strapline}<span class="strapline">{shelf.strapline}</span>{/if}
        {#if shelf.title}<h2>{shelf.title}</h2>{/if}
      </div>
      {#if shelf.more}
        <button class="more" onclick={() => youtube.open(shelf.more!)}>{t("Show all")}</button>
      {/if}
    </header>
  {/if}

  {#if moods}
    <div class="moods">
      {#each items as item, i (i)}
        {#if item.type === "card"}
          <button class="mood" style:--mood={colour(item)} onclick={() => youtube.open(item.browse)}
            >{item.title}</button
          >
        {/if}
      {/each}
    </div>
  {:else if shelf.style === "list"}
    <SongRows {items} {list}>
      {#snippet row(item, i)}
        {#if item.type === "song"}
          <SongRow
            song={plainSong(item)}
            number={numbered ? i + 1 : null}
            {showAlbum}
            onplay={() => playFrom(i)}
            onunlike={liked ? () => likes.removeWithUndo({ id: item.video_id, title: item.title }) : undefined}
            onremove={own && item.set_video_id ? () => playlists.remove(own, item) : undefined}
          />
        {:else}
          <CardRow card={item} />
        {/if}
      {/snippet}
    </SongRows>
  {:else}
    <div class="grid">
      {#each items as item, i (i)}
        <Tile {item} onplay={item.type === "song" ? () => playFrom(i) : undefined} />
      {/each}
    </div>
  {/if}

  {#if error}<p class="error-box" role="alert">{error}</p>{/if}
  {#if token}
    <button class="secondary load" onclick={more} disabled={loading}>
      {#if loading}<span class="spinner"></span>{:else}<Icon name="plus" size={16} />{/if}
      {t("Show more")}
    </button>
  {/if}
</section>
{/if}

<style>
  .shelf {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    min-width: 0;
  }

  header {
    display: flex;
    align-items: flex-end;
    gap: var(--space-3);
  }

  .titles {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .strapline {
    color: var(--text-muted);
    font-size: var(--text-sm);
    text-transform: var(--label-case);
    font-family: var(--font-label);
    letter-spacing: var(--label-tracking);
  }

  h2 {
    font-size: var(--text-xl);
  }

  .more {
    padding: var(--space-1) var(--space-3);
    border: var(--border-width) solid var(--border);
    border-radius: var(--radius-pill);
    background: transparent;
    color: var(--text-secondary);
    font-size: var(--text-sm);
    cursor: pointer;
  }

  .more:hover {
    background: var(--surface-2);
    color: var(--text-primary);
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(168px, 1fr));
    gap: var(--space-3) var(--space-2);
  }

  .moods {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
    gap: var(--space-2);
  }

  .mood {
    padding: var(--space-3) var(--space-4);
    border: none;
    border-left: 6px solid var(--mood); /* token-ok: a mood's colour stripe */
    border-radius: var(--radius-md);
    background: var(--surface-2);
    color: var(--text-primary);
    font-weight: var(--weight-medium);
    text-align: left;
    cursor: pointer;
  }

  .mood:hover {
    background: var(--surface-3);
  }

  .load {
    align-self: flex-start;
  }
</style>
