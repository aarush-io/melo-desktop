<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { player } from "../lib/api";
  import { lyricsStore } from "../lib/lyrics.svelte";
  import { playerStore } from "../lib/player.svelte";

  /** The song's lyrics, following the music when they have timings. */
  let { size = "panel" }: { size?: "panel" | "stage" } = $props();

  $effect(() => lyricsStore.watch());

  const lyrics = $derived(lyricsStore.lyrics);
  const position = $derived(playerStore.state.position_ms);
  const active = $derived.by(() => {
    const lines = lyrics?.synced ?? [];
    let lo = 0;
    let hi = lines.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if ((lines[mid]?.start_ms ?? 0) <= position) lo = mid + 1;
      else hi = mid;
    }
    return lo - 1;
  });

  let box: HTMLElement | undefined = $state();
  /** Paused while the user scrolls by hand, so the view doesn't fight them. */
  let userScrolledAt = 0;
  $effect(() => {
    if (!box || active < 0 || Date.now() - userScrolledAt < 4000) return;
    const line = box.querySelector<HTMLElement>(`[data-line="${active}"]`);
    if (!line) return;
    // Scroll only the lyrics: scrollIntoView would also scroll every box around them,
    // which pushed the full-screen view's Close button out from under the pointer.
    const lineBox = line.getBoundingClientRect();
    const top = box.scrollTop + lineBox.top - box.getBoundingClientRect().top - box.clientHeight / 2 + lineBox.height / 2;
    box.scrollTo({ top: Math.max(0, top), behavior: "smooth" });
  });

  function wordShown(start: number): boolean {
    return position >= start;
  }
</script>

<div
  class="lyrics {size}"
  role="region"
  aria-label={t("Lyrics")}
  bind:this={box}
  onwheel={() => (userScrolledAt = Date.now())}
  ontouchmove={() => (userScrolledAt = Date.now())}
>
  {#if !playerStore.state.track}
    <p class="state">{t("Play a song to see its lyrics.")}</p>
  {:else if lyricsStore.loading}
    <p class="state"><span class="spinner" aria-label={t("Loading")}></span> {t("Looking for lyrics")}</p>
  {:else if lyricsStore.error}
    <p class="state">
      {lyricsStore.error}
      <button class="text-button" onclick={() => lyricsStore.retry()}>{t("Try again")}</button>
    </p>
  {:else if !lyrics}
    <p class="state">{t("No lyrics found for this song.")}</p>
  {:else if lyrics.instrumental}
    <p class="state">{t("This song is instrumental.")}</p>
  {:else if lyrics.synced.length > 0}
    <ol>
      {#each lyrics.synced as line, i (i)}
        <li
          data-line={i}
          class:active={i === active}
          class:past={i < active}
        >
          <button onclick={() => player.seek(line.start_ms)} title={t("Play from here")}>
            {#if line.words && line.words.length > 0 && i === active}
              {#each line.words as word, w (w)}<span class="word" class:sung={wordShown(word.start_ms)}
                  >{word.text}</span
                >{/each}
            {:else}
              {line.text || "♪"}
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
    height: 100%;
    overflow-y: auto;
    scrollbar-width: thin;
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
    display: block;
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

  .panel {
    font-size: var(--text-lg);
    line-height: var(--leading-tight);
  }

  .panel li {
    margin: var(--space-1) 0;
  }

  .stage {
    font-size: clamp(1.5rem, 2.6vw, 2.5rem);
    line-height: var(--leading-tight);
  }

  .stage ol {
    padding: 30vh var(--space-4) 50vh;
  }

  .stage li {
    margin: var(--space-3) 0;
  }

  .stage li button:hover {
    background: color-mix(in srgb, var(--text-primary) 8%, transparent);
  }

  .stage li.active button {
    transform: scale(1.02);
    transform-origin: left center;
  }

  .plain {
    white-space: pre-line;
    margin: 0;
    padding: var(--space-3) var(--space-4);
    color: var(--text-primary);
  }

  .stage .plain {
    font-size: var(--text-xl);
    padding-top: 20vh;
  }

  .credit {
    margin: 0;
    padding: var(--space-2) var(--space-4) var(--space-4);
    color: var(--text-muted);
    font-size: var(--text-xs);
  }
</style>
