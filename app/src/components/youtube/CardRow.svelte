<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import Icon from "../Icon.svelte";
  import { youtube } from "../../lib/youtube.svelte";
  import type { YouTubeCard } from "../../lib/types";

  /** An album, artist or playlist as a row in a list. */
  let { card }: { card: YouTubeCard } = $props();

  const kindLabel: Record<YouTubeCard["kind"], string> = {
    album: "Album",
    artist: "Artist",
    playlist: "Playlist",
    profile: "Profile",
    category: "Mood",
  };
  let failed = $state(false);
  $effect.pre(() => {
    void card.thumbnail;
    failed = false;
  });
  const round = $derived(card.kind === "artist" || card.kind === "profile");
</script>

<div class="row">
  <button class="main" onclick={() => youtube.open(card.browse)}>
    <span class="thumb" class:round>
      {#if card.thumbnail && !failed}
        <img
          src={card.thumbnail}
          alt=""
          loading="lazy"
          referrerpolicy="no-referrer"
          onerror={() => (failed = true)}
        />
      {:else}
        <Icon name={round ? "user" : "note"} size={18} />
      {/if}
    </span>
    <span class="meta">
      <span class="title">
        {card.title}
        {#if card.explicit}<span class="explicit" title={t("Explicit")}>{t("E")}</span>{/if}
      </span>
      <span class="sub">{card.subtitle ?? t(kindLabel[card.kind])}</span>
    </span>
    <Icon name="forward" size={18} />
  </button>
  {#if card.play_playlist_id}
    <button
      class="play"
      title={t("Play {title}", { title: card.title })}
      onclick={() => youtube.playPlaylist(card.play_playlist_id!, "play")}
      ><Icon name="play" size={16} /></button
    >
  {:else}
    <span class="play-space"></span>
  {/if}
</div>

<style>
  .row {
    display: flex;
    align-items: center;
    border-radius: var(--radius-md);
  }

  .row:hover,
  .row:focus-within {
    background: var(--surface-2);
  }

  button {
    border: none;
    background: transparent;
    color: inherit;
    cursor: pointer;
  }

  .main {
    flex: 1;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
    min-width: 0;
    text-align: left;
    color: var(--text-muted);
  }

  .thumb {
    flex: none;
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    border-radius: var(--radius-sm);
    overflow: hidden;
    background: var(--surface-3);
  }

  .thumb.round {
    border-radius: var(--radius-round);
  }

  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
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
    color: var(--text-primary);
    font-weight: var(--weight-medium);
  }

  .sub {
    font-size: var(--text-sm);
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

  .play-space {
    flex: none;
    width: 30px;
    margin-right: var(--space-2);
  }

  .play {
    flex: none;
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    margin-right: var(--space-2);
    border-radius: var(--radius-pill);
    color: var(--text-secondary);
    visibility: hidden;
  }

  .row:hover .play,
  .row:focus-within .play {
    visibility: visible;
  }

  .play:hover {
    background: var(--surface-3);
    color: var(--text-primary);
  }
</style>
