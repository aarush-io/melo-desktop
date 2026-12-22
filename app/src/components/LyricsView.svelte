<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { player } from "../lib/api";
  import { lyricsStore } from "../lib/lyrics.svelte";
  import { gapAt, lineAt, shape, type Gap } from "../lib/lyrics-shape";
  import { playerStore } from "../lib/player.svelte";
  import type { LyricsLook } from "../lib/types";

  /** The song's lyrics, following the music when they have timings. */
  let {
    size = "panel",
    look = { size: 100, align: "left" },
    onlook,
  }: {
    size?: "panel" | "stage";
    look?: LyricsLook;
    /** The listener changed the text size here (Ctrl + mouse wheel). */
    onlook?: (look: LyricsLook) => void;
  } = $props();

  $effect(() => lyricsStore.watch());

  const lyrics = $derived(lyricsStore.lyrics);
  const track = $derived(playerStore.state.track);
  const position = $derived(playerStore.state.position_ms);
  const shaped = $derived(shape(lyrics?.synced ?? [], lyricsStore.offset));
  const active = $derived(lineAt(shaped.lines, position));
  const gap = $derived(gapAt(shaped.gaps, position));
  const gapsBefore = $derived.by(() => {
    const map = new Map<number, Gap>();
    for (const g of shaped.gaps) map.set(g.before, g);
    return map;
  });

  /** How far through a gap the music is, 0 to 1, for the three dots. */
  function progress(g: Gap): number {
    return Math.max(0, Math.min(1, (position - g.from) / Math.max(1, g.to - g.from)));
  }

  let box: HTMLElement | undefined = $state();
  /** Paused while the user scrolls by hand, so the view doesn't fight them. */
  let userScrolledAt = 0;
  $effect(() => {
    const target = gap ? `[data-gap="${gap.before}"]` : active >= 0 ? `[data-line="${active}"]` : null;
    if (!box || !target || Date.now() - userScrolledAt < 4000) return;
    const row = box.querySelector<HTMLElement>(target);
    if (!row) return;
    // Scroll only the lyrics: scrollIntoView would also scroll every box around them,
    // which pushed the full-screen view's Close button out from under the pointer.
    const rowBox = row.getBoundingClientRect();
    const top = box.scrollTop + rowBox.top - box.getBoundingClientRect().top - box.clientHeight / 2 + rowBox.height / 2;
    box.scrollTo({ top: Math.max(0, top), behavior: "smooth" });
  });

  // Ctrl + mouse wheel sizes the lyrics here. The listener is added by hand: it must be
  // allowed to stop the page from zooming, which a passive one can't.
  $effect(() => {
    if (!box) return;
    const el = box;
    const onwheel = (e: WheelEvent) => {
      if (!e.ctrlKey && !e.metaKey) {
        userScrolledAt = Date.now();
        return;
      }
      e.preventDefault();
      if (!onlook) return;
      const next = Math.max(70, Math.min(160, look.size + (e.deltaY < 0 ? 5 : -5)));
      if (next !== look.size) onlook({ ...look, size: next });
    };
    el.addEventListener("wheel", onwheel, { passive: false });
    return () => el.removeEventListener("wheel", onwheel);
  });

  function wordShown(start: number): boolean {
    return position >= start;
  }
</script>

<div
  class="lyrics {size}"
  class:center={look.align === "center"}
  style:--lyrics-scale={look.size / 100}
  role="region"
  aria-label={t("Lyrics")}
  bind:this={box}
  ontouchmove={() => (userScrolledAt = Date.now())}
>
  {#if lyricsStore.note}
    <p class="note" role="status">{lyricsStore.note}</p>
  {/if}
  {#if !track}
    <p class="state">{t("Play a song to see its lyrics.")}</p>
  {:else if lyricsStore.loading}
    <p class="state"><span class="spinner" aria-label={t("Loading")}></span> {t("Looking for lyrics")}</p>
  {:else if lyricsStore.error}
    <p class="state">
      {lyricsStore.error}
      <button class="text-button" onclick={() => lyricsStore.retry()}>{t("Try again")}</button>
    </p>
  {:else if !lyrics}
    <p class="state">
      {t("No lyrics found for this song.")}
      <button class="text-button" onclick={() => (lyricsStore.picking = true)}>{t("Search for them")}</button>
    </p>
  {:else if lyrics.instrumental}
    <p class="state">{t("This song is instrumental.")}</p>
  {:else if shaped.lines.length > 0}
    <ol>
      {#each shaped.lines as line, i (line.index)}
        {@const before = gapsBefore.get(i)}
        {#if before}
          <!-- The intro, or the music playing alone: dots that fill until the next line. -->
          {@const playing = gap === before}
          {@const p = playing ? progress(before) : 0}
          <li class="gap" class:intro={i === 0} class:playing data-gap={i} aria-hidden={!playing}>
            {#if i === 0 && track}
              <span class="intro-name">{track.title}</span>
              <span class="intro-artist">{track.artist}</span>
            {/if}
            <span class="dots" aria-label={t("Waiting for the next line")}>
              {#each [0, 1, 2] as k (k)}
                <span class="dot" style:--fill={Math.max(0, Math.min(1, p * 3 - k))}></span>
              {/each}
            </span>
          </li>
        {/if}
        <li
          data-line={i}
          class:active={i === active && !gap}
          class:past={i < active || (i === active && gap !== null)}
          class:soon={i > active && i <= active + 2}
          class:verse={line.verse}
          class:second={line.singer === 2}
          class:first={line.singer === 1}
        >
          <button onclick={() => player.seek(Math.max(0, line.start))} title={t("Play from here")}>
            {#if line.text}
              <span class="main">
                {#if line.words.length > 0 && i === active}
                  {#each line.words as word, w (w)}<span class="word" class:sung={wordShown(word.start_ms)}
                      >{word.text}</span
                    >{/each}
                {:else}
                  {line.text}
                {/if}
              </span>
            {/if}
            {#if line.background}
              <span class="background" class:alone={!line.text}>{line.background}</span>
            {/if}
          </button>
        </li>
      {/each}
    </ol>
  {:else if lyrics.plain}
    <p class="plain">{lyrics.plain}</p>
  {/if}
  {#if lyrics?.credit && !lyricsStore.loading}
    <p class="credit">{lyrics.credit}</p>
  {/if}
</div>

<style>
  .lyrics {
    position: relative;
    height: 100%;
    overflow-y: auto;
    scrollbar-width: thin;
    --lyrics-scale: 1;
  }

  /* "Lyrics 0.3 s later": a quiet word at the top, gone after a moment. */
  .note {
    position: sticky;
    top: var(--space-2);
    z-index: 1;
    width: fit-content;
    margin: 0 auto;
    padding: var(--space-1) var(--space-3);
    border-radius: var(--radius-pill);
    background: var(--surface-3);
    color: var(--text-primary);
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    box-shadow: var(--shadow-1);
    animation: note-in var(--duration-fast) var(--ease-standard);
  }

  /* On the song view: a frosted chip like its menus, a little lower and larger. */
  .stage .note {
    /* Below the song view's buttons. */
    top: calc(var(--space-7) + var(--space-6));
    padding: var(--space-2) var(--space-4);
    border: var(--border-width) solid var(--border);
    background: var(--float-bg);
    backdrop-filter: var(--float-blur);
    color: var(--text-primary);
    font-size: var(--text-md);
    box-shadow: var(--shadow-raised);
  }

  @keyframes note-in {
    from {
      opacity: 0;
      transform: translateY(-4px);
    }
  }

  .state {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--space-2);
    padding: var(--space-4);
    margin: 0;
    color: var(--text-muted);
    font-size: var(--text-sm);
  }

  ol {
    list-style: none;
    margin: 0;
    padding: var(--space-2) var(--space-3) 40vh;
  }

  li button {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.15em;
    width: 100%;
    padding: var(--space-1) var(--space-2);
    border: none;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text-muted);
    font: inherit;
    font-weight: var(--weight-bold);
    text-align: left;
    cursor: pointer;
    transition:
      color var(--duration-normal) var(--ease-standard),
      transform var(--duration-normal) var(--ease-standard);
  }

  li button:hover {
    background: var(--surface-2);
  }

  /* A new verse: a little more room above it. */
  li.verse {
    margin-top: 1.1em;
  }

  /* Centred lyrics; a duet keeps its two sides. */
  .center li button {
    align-items: center;
    text-align: center;
  }

  .center li.first button {
    align-items: flex-start;
    text-align: left;
  }

  /* The second singer answers from the other side. */
  li.second button {
    align-items: flex-end;
    text-align: right;
  }

  /* Sung behind the line: smaller and quieter, under it. */
  .background {
    font-size: 0.72em;
    font-weight: var(--weight-medium);
    opacity: 0.7;
  }

  .background.alone {
    font-style: italic;
  }

  /* Sung lines fade back so the current one stands out. */
  li.past button {
    color: var(--text-muted);
    opacity: 0.55;
  }

  li.active button {
    color: var(--text-primary);
    opacity: 1;
  }

  .word {
    color: var(--text-muted);
    transition: color var(--duration-fast) linear;
  }

  .word.sung {
    color: var(--text-primary);
  }

  /* The intro and the gaps take no room until the music reaches them. */
  .gap {
    display: grid;
    justify-items: start;
    gap: 0.2em;
    max-height: 0;
    padding: 0 var(--space-2);
    overflow: hidden;
    opacity: 0;
    transition:
      max-height var(--spring-gentle-ms) var(--spring-gentle),
      opacity var(--duration-normal) var(--ease-standard),
      padding var(--spring-gentle-ms) var(--spring-gentle);
  }

  .gap.playing {
    max-height: 6em;
    padding: var(--space-2);
    opacity: 1;
  }

  .center .gap {
    justify-items: center;
  }

  .intro-name {
    font-size: 0.8em;
    font-weight: var(--weight-bold);
    color: var(--text-primary);
  }

  .intro-artist {
    font-size: 0.55em;
    font-weight: var(--weight-medium);
    color: var(--text-muted);
  }

  .dots {
    display: flex;
    gap: 0.35em;
    padding: 0.2em 0;
  }

  /* Each dot fills in its third of the wait. */
  .dot {
    --fill: 0;
    width: 0.42em;
    height: 0.42em;
    border-radius: var(--radius-round);
    background: currentColor;
    color: var(--text-primary);
    opacity: calc(0.22 + var(--fill) * 0.78);
    transform: scale(calc(0.7 + var(--fill) * 0.3));
    transition:
      opacity 120ms linear,
      transform 120ms linear;
  }

  .panel {
    font-size: calc(var(--text-lg) * var(--lyrics-scale));
    line-height: var(--leading-tight);
  }

  .panel li {
    margin: var(--space-1) 0;
  }

  .panel li.verse {
    margin-top: 1em;
  }

  .stage {
    font-size: calc(clamp(1.5rem, 2.6vw, 2.5rem) * var(--lyrics-scale));
    line-height: var(--leading-tight);
    scrollbar-width: none;
  }

  .stage::-webkit-scrollbar {
    display: none;
  }

  .stage ol {
    padding: 34vh var(--space-4) 50vh;
  }

  .stage li {
    margin: var(--space-3) 0;
  }

  .stage li.verse {
    margin-top: 1.4em;
  }

  .stage li.active button {
    transform: scale(1.02);
    transform-origin: left center;
  }

  .stage.center li.active button {
    transform-origin: center;
  }

  .stage li.second.active button {
    transform-origin: right center;
  }

  /* Full screen: white on the dark stage, the line being sung brightest, its sung words
     in the cover's colour with a soft glow; the next two lines close to white. */
  .stage li button,
  .stage li.past button {
    color: var(--stage-line-idle);
    opacity: 1;
  }

  .stage li.soon button {
    color: var(--stage-line-soon);
  }

  .stage li.active button {
    color: var(--stage-fg-strong);
  }

  /* No bar behind a line on hover: the line brightens instead. */
  .stage li button:hover {
    background: transparent;
  }

  .stage li:not(.active) button:hover {
    color: var(--stage-line-hover);
  }

  .stage .word {
    color: var(--stage-fg-strong);
  }

  .stage .word.sung {
    color: var(--stage-sung, var(--stage-sung-base));
    text-shadow: 0 0 18px color-mix(in srgb, var(--stage-sung, var(--stage-sung-base)) 70%, transparent);
  }

  .stage .dot,
  .stage .intro-name {
    color: var(--stage-fg-strong);
  }

  .stage .intro-artist {
    color: var(--stage-fg-soft);
  }

  /* Messages sit in the middle of the lyrics area. */
  .stage .state {
    box-sizing: border-box;
    min-height: 100%;
    justify-content: center;
    align-content: center;
    text-align: center;
    font-size: var(--text-lg);
  }

  .stage .state,
  .stage .credit,
  .stage .plain {
    color: var(--stage-fg-soft);
  }

  :global(:root[data-motion="off"]) .gap,
  :global(:root[data-motion="off"]) .dot {
    transition: none;
  }

  @media (prefers-reduced-motion: reduce) {
    .gap,
    .dot {
      transition: none;
    }
  }

  .plain {
    white-space: pre-line;
    margin: 0;
    padding: var(--space-3) var(--space-4);
    color: var(--text-primary);
  }

  .center .plain {
    text-align: center;
  }

  .stage .plain {
    font-size: calc(var(--text-xl) * var(--lyrics-scale));
    padding-top: 20vh;
  }

  .credit {
    margin: 0;
    padding: var(--space-2) var(--space-4) var(--space-4);
    color: var(--text-muted);
    font-size: var(--text-xs);
  }
</style>
