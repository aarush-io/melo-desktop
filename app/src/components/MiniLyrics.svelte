<script lang="ts">
  // The line being sung, large, filling as it is sung, with the next one small under it: the
  // mini-player's Lyrics style.
  import { createClock } from "../lib/clock";
  import { t } from "../lib/i18n.svelte";
  import { startLoop } from "../lib/loop";
  import { lyricsStore } from "../lib/lyrics.svelte";
  import { gapAt, isRtl, lineAt, shape, sungPart, wordTimes } from "../lib/lyrics-shape";
  import { motionLevel } from "../lib/motion";
  import { playerStore } from "../lib/player.svelte";
  import { romanize } from "../lib/romanize";
  import type { LyricsLatin } from "../lib/types";

  let { latin = "off" }: { latin?: LyricsLatin } = $props();

  $effect(() => lyricsStore.watch());

  const position = $derived(playerStore.state.position_ms);
  const playing = $derived(playerStore.state.status === "playing");
  const track = $derived(playerStore.state.track);
  const show = (s: string) => (latin === "off" ? s : romanize(s));
  const shaped = $derived.by(() => {
    const s = shape(lyricsStore.lyrics?.synced ?? [], lyricsStore.offset);
    return {
      gaps: s.gaps,
      lines: s.lines.map((l) => ({
        ...l,
        text: show(l.text || l.background || ""),
        words: l.words.map((w) => ({ ...w, text: show(w.text) })),
      })),
    };
  });
  const active = $derived(lineAt(shaped.lines, position));
  const gap = $derived(gapAt(shaped.gaps, position));
  const line = $derived(gap ? undefined : shaped.lines[active]);
  const next = $derived(shaped.lines[gap ? gap.before : active + 1]);
  const words = $derived(line ? wordTimes(line, shaped.lines[active + 1]?.start ?? null) : []);
  /** What to say when there is no line to show. */
  const quiet = $derived(
    !track
      ? t("Nothing playing")
      : lyricsStore.loading
        ? t("Looking for lyrics")
        : lyricsStore.error || shaped.lines.length === 0
          ? track.title
          : null,
  );

  const clock = createClock();
  $effect(() => clock.sync(position, playing));

  let box: HTMLElement | undefined = $state();
  $effect(() => {
    if (!box || words.length === 0) return;
    if (!playing) void position;
    const spans = [...box.querySelectorAll<HTMLElement>(".ly-word")];
    const paint = () => {
      const now = clock.now();
      const whole = motionLevel() !== "full";
      words.forEach((w, i) => {
        spans[i]?.style.setProperty("--ly-p", (whole ? Number(now >= w.from) : sungPart(w, now)).toFixed(3));
      });
    };
    paint();
    if (!playing) return;
    return startLoop(() => {
      paint();
      return true;
    });
  });

  /** Long lines are set smaller, so they fit. */
  const step = (text: string) => ([...text].length > 62 ? "long" : [...text].length > 34 ? "medium" : "short");
</script>

<div class="mini-lyrics" bind:this={box}>
  {#if line}
    <p class="line {step(line.text)}" dir="auto" style:--ly-way={isRtl(line.text) ? "-90deg" : null}>
      {#each words as w, i (i)}<span class="ly-word">{w.text}</span>{/each}
    </p>
  {:else if quiet}
    <p class="line {step(quiet)}">{quiet}</p>
  {:else}
    <p class="line dots" aria-label={t("Waiting for the next line")}>• • •</p>
  {/if}
  {#if next && !quiet}<p class="next" dir="auto">{next.text}</p>{/if}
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
