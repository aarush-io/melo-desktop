<script lang="ts">
  // The line being sung, large, filling as it is sung, with the next one small under it: the
  // mini-player's Lyrics style.
  import SungWords from "./SungWords.svelte";
  import { currentLine } from "../lib/current-line.svelte";
  import { t } from "../lib/i18n.svelte";
  import { lyricsStore } from "../lib/lyrics.svelte";
  import { isRtl } from "../lib/lyrics-shape";
  import { playerStore } from "../lib/player.svelte";
  import type { LyricsLatin } from "../lib/types";

  let { latin = "off" }: { latin?: LyricsLatin } = $props();

  const now = currentLine(() => latin);
  const track = $derived(playerStore.state.track);
  /** What to say when there is no line to show. */
  const quiet = $derived(
    !track
      ? t("Nothing playing")
      : lyricsStore.loading
        ? t("Looking for lyrics")
        : lyricsStore.error || !now.timed
          ? track.title
          : null,
  );

  /** Long lines are set smaller, so they fit. */
  const step = (text: string) => ([...text].length > 62 ? "long" : [...text].length > 34 ? "medium" : "short");
</script>

<div class="mini-lyrics">
  {#if now.line}
    <p class="line {step(now.line.text)}" dir="auto" style:--ly-way={isRtl(now.line.text) ? "-90deg" : null}>
      <SungWords words={now.words} />
    </p>
  {:else if quiet}
    <p class="line {step(quiet)}">{quiet}</p>
  {:else}
    <p class="line dots" aria-label={t("Waiting for the next line")}>• • •</p>
  {/if}
  {#if now.next && !quiet}<p class="next" dir="auto">{now.next.text}</p>{/if}
</div>

<style>
  .mini-lyrics {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: var(--space-2);
    min-height: 0;
    overflow: hidden;
  }

  p {
    margin: 0;
  }

  .line {
    display: -webkit-box;
    overflow: hidden;
    -webkit-box-orient: vertical;
    line-clamp: 3;
    -webkit-line-clamp: 3;
    /* Room for the tails of letters, and no glow: the box would cut both off. */
    padding-bottom: 0.12em;
    font-weight: var(--weight-bold);
    line-height: var(--leading-tight);
    --lyrics-glow-strength: 0%;
  }

  .short {
    font-size: 1.75rem;
  }

  .medium {
    font-size: 1.4rem;
  }

  .long {
    font-size: 1.1rem;
  }

  .dots {
    font-size: 1.4rem;
    opacity: 0.7;
  }

  .next {
    overflow: hidden;
    color: var(--mini-soft);
    font-size: var(--text-sm);
    white-space: nowrap;
    text-overflow: ellipsis;
  }
</style>
