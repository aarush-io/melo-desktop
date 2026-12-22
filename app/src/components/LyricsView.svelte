<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { player } from "../lib/api";
  import { lyricsStore } from "../lib/lyrics.svelte";
  import { createClock } from "../lib/clock";
  import { startLoop } from "../lib/loop";
  import { gapAt, isRtl, lineAt, shape, sungPart, wordTimes, type Gap } from "../lib/lyrics-shape";
  import { motionLevel } from "../lib/motion";
  import { romanize } from "../lib/romanize";
  import { SPRINGS, stepSpring } from "../lib/spring";
  import { playerStore } from "../lib/player.svelte";
  import type { LyricsLook } from "../lib/types";

  /** The song's lyrics, following the music when they have timings. */
  let {
    size = "panel",
    look = { size: 100, align: "left", latin: "off" },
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
  const written = $derived(shape(lyrics?.synced ?? [], lyricsStore.offset));
  // In Latin letters instead: the words keep their times.
  const shaped = $derived(
    look.latin !== "instead"
      ? written
      : {
          gaps: written.gaps,
          lines: written.lines.map((l) => ({
            ...l,
            text: romanize(l.text),
            background: l.background && romanize(l.background),
            words: l.words.map((w) => ({ ...w, text: romanize(w.text) })),
          })),
        },
  );
  /** The line in Latin letters, to show under it, when that says something new. */
  function latin(text: string): string | null {
    if (look.latin !== "under" || !text) return null;
    const own = romanize(text);
    return own === text ? null : own;
  }
  const plain = $derived.by(() => {
    const text = lyrics?.plain ?? "";
    if (look.latin === "instead") return romanize(text);
    if (look.latin === "off") return text;
    return text
      .split("\n")
      .map((l) => (latin(l) ? `${l}\n${latin(l)}` : l))
      .join("\n");
  });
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
  /** Set while the user scrolls by hand, and a moment after, so the view doesn't fight them. */
  let browsing = $state(false);
  let browsingTimer: ReturnType<typeof setTimeout> | undefined;
  function browse() {
    browsing = true;
    clearTimeout(browsingTimer);
    browsingTimer = setTimeout(() => (browsing = false), 4000);
  }
  $effect(() => () => clearTimeout(browsingTimer));

  // The row playing is kept in the middle by a spring. It keeps its speed when the next line
  // comes, and it aims at where the row is now, which moves while a gap opens or closes.
  let speed = 0;
  let placed: string | null = null;
  $effect(() => {
    const target = gap ? `[data-gap="${gap.before}"]` : active >= 0 ? `[data-line="${active}"]` : null;
    void look.size;
    void look.align;
    if (!box || !target || browsing) return;
    const el = box;
    const row = el.querySelector<HTMLElement>(target);
    if (!row) return;
    // Only the lyrics scroll: scrollIntoView would also scroll every box around them, which
    // pushed the full-screen view's Close button out from under the pointer.
    const middle = () =>
      Math.max(0, Math.min(el.scrollHeight - el.clientHeight, row.offsetTop + row.offsetHeight / 2 - el.clientHeight / 2));
    const motion = motionLevel();
    // A song's first line is simply there; so is every line when nothing may move.
    if (motion === "off" || placed !== lyricsStore.key) {
      placed = lyricsStore.key;
      speed = 0;
      el.scrollTop = middle();
      return;
    }
    if (motion === "calm") {
      el.scrollTo({ top: middle(), behavior: "smooth" });
      return;
    }
    let x = el.scrollTop;
    let spent = 0;
    return startLoop((dt) => {
      spent += dt;
      const to = middle();
      [x, speed] = stepSpring(x, speed, to, SPRINGS.gentle, dt / 1000);
      const settled = Math.abs(x - to) < 0.4 && Math.abs(speed) < 4;
      el.scrollTop = settled ? to : x;
      // Watches a little longer than it moves, for a gap still opening.
      return !settled || spent < 1000;
    });
  });

  // The words of the line playing fill as they are sung, every frame while the music plays.
  const clock = createClock();
  const playing = $derived(playerStore.state.status === "playing");
  $effect(() => clock.sync(position, playing));
  const words = $derived.by(() => {
    const line = gap ? undefined : shaped.lines[active];
    return line ? wordTimes(line, shaped.lines[active + 1]?.start ?? null) : [];
  });
  $effect(() => {
    if (!box || words.length === 0) return;
    // Paused, a seek is the only thing that moves the fill; playing, the loop does.
    if (!playing) void position;
    const spans = [...box.querySelectorAll<HTMLElement>(`[data-line="${active}"] .ly-word`)];
    const drawn: string[] = [];
    const paint = () => {
      const now = clock.now();
      // Only Full sweeps inside a word; otherwise it turns as a whole when it is sung.
      const whole = motionLevel() !== "full";
      words.forEach((w, i) => {
        const p = (whole ? Number(now >= w.from) : sungPart(w, now)).toFixed(3);
        if (drawn[i] === p) return;
        drawn[i] = p;
        spans[i]?.style.setProperty("--ly-p", p);
      });
    };
    paint();
    if (!playing) return;
    return startLoop(() => {
      paint();
      return true;
    });
  });

  /** Steps from the line playing, for how small and soft a line is on the song view. */
  function away(i: number): number {
    const at = gap ? gap.before : Math.max(0, active);
    return Math.min(6, Math.abs(i - at));
  }

  // Ctrl + mouse wheel sizes the lyrics here. The listener is added by hand: it must be
  // allowed to stop the page from zooming, which a passive one can't.
  $effect(() => {
    if (!box) return;
    const el = box;
    const onwheel = (e: WheelEvent) => {
      if (!e.ctrlKey && !e.metaKey) {
        browse();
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
</script>

<div
  class="lyrics {size}"
  class:center={look.align === "center"}
  class:browsing
  style:--lyrics-scale={look.size / 100}
  role="region"
  aria-label={t("Lyrics")}
  bind:this={box}
  ontouchmove={browse}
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
          style:--away={size === "stage" ? away(i) : null}
          class:far={away(i) > 2}
        >
          <button onclick={() => player.seek(Math.max(0, line.start))} title={t("Play from here")}>
            {#if line.text}
              <span class="main" dir="auto" style:--ly-way={isRtl(line.text) ? "-90deg" : null}>
                {#if i === active && !gap}
                  {#each words as word, w (w)}<span class="ly-word">{word.text}</span>{/each}
                {:else}
                  {line.text}
                {/if}
              </span>
            {/if}
            {#if latin(line.text)}
              <span class="latin">{latin(line.text)}</span>
            {/if}
            {#if line.background}
              <span class="background" class:alone={!line.text}>{line.background}</span>
            {/if}
          </button>
        </li>
      {/each}
    </ol>
  {:else if lyrics.plain}
    <p class="plain">{plain}</p>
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
    --past-opacity: 0.55;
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
    color: var(--ly-idle, var(--text-muted));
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

  /* The line in Latin letters, under it, in the line's own colour. */
  .latin {
    font-size: 0.68em;
    font-weight: var(--weight-medium);
    opacity: 0.85;
  }

  .background.alone {
    font-style: italic;
  }

  /* Sung lines fade back so the current one stands out. */
  li.past button {
    color: var(--ly-past, var(--text-muted));
    opacity: var(--past-opacity);
  }

  li.active button {
    color: var(--ly-sung, var(--text-primary));
    opacity: 1;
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
    /* Light is for the dark song view: on a pale panel a glow is only a smudge. */
    --lyrics-glow-strength: 0%;
    --lyrics-shine: 0%;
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

  /* Each line is a little smaller the further it is from the one playing. */
  .stage li button {
    transform: scale(calc(1.02 - var(--away, 0) * var(--lyrics-shrink)));
    transform-origin: left center;
    transition:
      color var(--duration-slow) var(--ease-standard),
      filter var(--duration-slow) var(--ease-standard),
      transform var(--spring-gentle-ms) var(--spring-gentle);
  }

  .stage.center li button {
    transform-origin: center;
  }

  .stage li.second button {
    transform-origin: right center;
  }

  /* Far lines go soft, until someone scrolls to read them. Under Motion Full only. */
  :global(:root:not([data-motion])) .stage:not(.browsing) li.far button:not(:hover, :focus-visible) {
    filter: blur(var(--lyrics-blur));
  }

  .stage.browsing li button {
    transform: none;
  }

  /* Full screen: white on the dark stage, the line being sung brightest, its sung words
     in the cover's colour with a soft glow; the next two lines close to white. */
  .stage {
    --past-opacity: 1;
    --lyrics-rest: var(--lyrics-unsung);
  }

  .stage li button {
    color: var(--ly-idle, var(--stage-line-idle));
  }

  .stage li.past button {
    color: var(--ly-past, var(--stage-line-idle));
  }

  .stage li.soon button {
    color: var(--ly-soon, var(--stage-line-soon));
  }

  .stage li.active button {
    color: var(--ly-sung, var(--stage-fg-strong));
  }

  /* No bar behind a line on hover: the line brightens instead. */
  .stage li button:hover {
    background: transparent;
  }

  .stage li:not(.active) button:hover {
    color: var(--stage-line-hover);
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
  :global(:root[data-motion="off"]) .stage li button,
  :global(:root[data-motion="off"]) .dot {
    transition: none;
  }

  @media (prefers-reduced-motion: reduce) {
    .gap,
    .dot,
    .stage li button {
      transition: none;
    }

    .stage li.far button {
      filter: none !important;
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
