<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { playerStore } from "../lib/player.svelte";
  import Cover from "./Cover.svelte";
  import Icon from "./Icon.svelte";
  import LyricsView from "./LyricsView.svelte";

  /** The song playing, big, with its lyrics: for a second screen or across a room. */
  let { onclose }: { onclose: () => void } = $props();

  const track = $derived(playerStore.state.track);

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape") onclose();
  }
</script>

<svelte:window {onkeydown} />

<section class="stage" aria-label={t("Now playing")}>
  <div class="glow" aria-hidden="true"></div>
  <header>
    <button class="secondary close" title={t("Close (Esc)")} onclick={onclose}><Icon name="down" size={18} /> {t("Close")}</button>
  </header>
  {#if track}
    <div class="body">
      <div class="now">
        <!-- A video's thumbnail is wide: show it whole rather than cropped to a square. -->
        <div class="art"><Cover art={track.art} url={track.art_url} size="fill" fit="natural" label={track.album ?? ""} /></div>
        <h1>{track.title}</h1>
        <p class="artist">{track.artist}</p>
        {#if track.album}<p class="album">{track.album}</p>{/if}
      </div>
      <div class="words">
        <LyricsView size="stage" />
      </div>
    </div>
  {:else}
    <p class="nothing">{t("Nothing playing.")}</p>
  {/if}
</section>

<style>
  .stage {
    position: fixed;
    inset: var(--titlebar-height) 0 var(--player-height) 0;
    z-index: 30;
    display: flex;
    flex-direction: column;
    background: var(--bg);
    overflow: hidden;
    animation: rise var(--duration-normal) var(--ease-emphasized);
  }

  @keyframes rise {
    from {
      transform: translateY(24px);
      opacity: 0;
    }
  }

  .glow {
    position: absolute;
    inset: -20%;
    background: radial-gradient(
      circle at 25% 40%,
      var(--accent-glow, color-mix(in srgb, var(--accent) 30%, var(--bg))) 0%,
      var(--bg) 65%
    );
    pointer-events: none;
  }

  header {
    position: relative;
    z-index: 1;
    display: flex;
    flex: none;
    /* Maximised on Windows, the system title bar can overlap the top of the page, so the
       button keeps well clear of it. The cover in the player bar closes this view too. */
    padding: calc(var(--space-7) + env(titlebar-area-height, 0px)) var(--space-6) var(--space-3);
  }

  .close {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
  }

  .body {
    position: relative;
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(260px, 0.8fr) 1.2fr;
    grid-template-rows: minmax(0, 1fr);
    gap: var(--space-7);
    padding: 0 var(--space-7);
  }

  /* Kept inside its row, so a tall cover can never spill up over the Close button. */
  .now {
    align-self: center;
    max-height: 100%;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    min-width: 0;
  }

  .art {
    width: min(100%, 42vh);
    margin-bottom: var(--space-4);
  }

  .art :global(.cover) {
    border-radius: var(--radius-lg);
    box-shadow: 0 24px 64px rgb(0 0 0 / 35%);
  }

  h1 {
    font-size: var(--text-2xl);
  }

  p {
    margin: 0;
  }

  .artist {
    font-size: var(--text-lg);
    color: var(--text-secondary);
  }

  .album {
    color: var(--text-muted);
  }

  .words {
    min-height: 0;
    mask-image: linear-gradient(transparent, #000 15%, #000 85%, transparent);
  }

  .nothing {
    position: relative;
    margin: auto;
    color: var(--text-muted);
  }

  @media (max-width: 1000px) {
    .body {
      grid-template-columns: 1fr;
    }
    .now {
      display: none;
    }
  }
</style>
