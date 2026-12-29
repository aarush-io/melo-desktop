<script lang="ts">
  import { playlists } from "../lib/playlists.svelte";
  // The song playing, big, with its lyrics. In the window it fills the page area, with the
  // title bar, sidebar and player bar still there; Expand takes the whole screen with only
  // the cover, the names and the lyrics. Always on its own solid, dark background.
  import { player } from "../lib/api";
  import { trackColour, trackPalette } from "../lib/palette";
  import { oklchToHex, parseHex, rgbToOklch } from "../lib/colour";
  import { createClock } from "../lib/clock";
  import type { Backdrop, LyricsColours, LyricsLook, Scene } from "../lib/types";
  import { stageColours } from "../lib/lyric-vars.svelte";
  import { t } from "../lib/i18n.svelte";
  import { menu } from "../lib/menu.svelte";
  import { playerStore } from "../lib/player.svelte";
  import { lyricsStore } from "../lib/lyrics.svelte";
  import { appWindow } from "../lib/window.svelte";
  import Cover from "./Cover.svelte";
  import { songFallback } from "../lib/cover-fallback";
  import Heart from "./Heart.svelte";
  import Icon from "./Icon.svelte";
  import { likeable, likes } from "../lib/likes.svelte";
  import LyricsView from "./LyricsView.svelte";
  import LyricsOptions from "./LyricsOptions.svelte";
  import Cassette from "./scenes/Cassette.svelte";
  import DotDisplay from "./scenes/DotDisplay.svelte";
  import Vinyl from "./scenes/Vinyl.svelte";

  let {
    scene,
    backdrop = "glow",
    onscene,
    onclose,
    onqueue,
    onlyrics,
    lyricsLook,
    onlyricslook,
    lyricsColours,
  }: {
    scene: Scene;
    /** What sits behind it. */
    backdrop?: Backdrop;
    onscene: (scene: Scene) => void;
    onclose: () => void;
    /** Opens the queue in the side panel. */
    onqueue: () => void;
    /** Moves the lyrics to the side panel. */
    onlyrics: () => void;
    /** How the lyrics look here, and its change. */
    lyricsLook: LyricsLook;
    onlyricslook: (look: LyricsLook) => void;
    lyricsColours: LyricsColours;
  } = $props();

  const track = $derived(playerStore.state.track);

  // A song without words (none found, or instrumental) gives the whole view to the cover:
  // the lyrics column closes and the cover or scene sits in the middle.
  $effect(() => lyricsStore.watch());
  const wordless = $derived(
    !!track &&
      !lyricsStore.loading &&
      !lyricsStore.error &&
      (!lyricsStore.lyrics || lyricsStore.lyrics.instrumental === true),
  );
  const full = $derived(appWindow.fullscreen);

  // One clock for the scene, kept in step with what the player reports.
  const clock = createClock();
  $effect(() => clock.sync(playerStore.state.position_ms, playerStore.state.status === "playing"));
  const playing = $derived(playerStore.state.status === "playing");
  // When the queue is one album, the record shows a gap between its songs.
  const albumMs = $derived.by(() => {
    const q = playerStore.queue.tracks;
    const id = track?.album_id;
    return id != null && q.length > 1 && q.every((x) => x.album_id === id) ? q.map((x) => x.duration_ms) : [];
  });
  const scenes: { value: Scene; label: string }[] = [
    { value: "classic", label: "Classic" },
    { value: "vinyl", label: "Vinyl" },
    { value: "cassette", label: "Cassette" },
    { value: "dot", label: "Dots" },
  ];

  // The background and the sung words take the cover's colour when there is one. Its art and
  // web address are what matter; the track object changes with every update from the player.
  const art = $derived(track?.art ?? null);
  const artWeb = $derived(track?.art_url ?? null);
  let tint = $state<string | null>(null);
  $effect(() => {
    tint = null;
    const cover = { art, art_url: artWeb };
    if (!cover.art && !cover.art_url) return;
    let stale = false;
    trackColour(cover)
      .then((hex) => {
        if (!stale) tint = hex;
      })
      .catch(() => {});
    return () => (stale = true);
  });

  // Aurora and Mesh use a few of the cover's colours; the tint stands in until they come.
  let colours = $state<string[]>([]);
  $effect(() => {
    colours = [];
    if (backdrop !== "aurora" && backdrop !== "mesh") return;
    const cover = { art, art_url: artWeb };
    if (!cover.art && !cover.art_url) return;
    let stale = false;
    void trackPalette(cover, 3).then((c) => !stale && (colours = c.map(dim)));
    return () => (stale = true);
  });

  const lyricVars = $derived(stageColours(tint, colours, backdrop, lyricsColours).vars);

  /** No lighter than mid-tone, so the words over it stay clear whatever the cover. */
  function dim(hex: string): string {
    const rgb = parseHex(hex);
    if (!rgb) return hex;
    const [L, C, H] = rgbToOklch(rgb);
    return oklchToHex([Math.min(L, 0.6), C, H]);
  }

  // The controls in the corner fade out a few seconds after the pointer stops, and come back
  // when it moves or when one of them has the keyboard focus.
  let awake = $state(true);
  let hideTimer: ReturnType<typeof setTimeout> | undefined;
  let tools: HTMLElement | undefined = $state();
  function wake() {
    awake = true;
    clearTimeout(hideTimer);
    hideTimer = setTimeout(sleep, 3000);
  }
  function sleep() {
    awake = false;
    // A click leaves its button focused, which would keep the row shown, and give the space
    // bar to a button nobody can see. Focus from the keyboard stays.
    const el = document.activeElement;
    const menuOpen = tools?.querySelector('[aria-expanded="true"]');
    if (el instanceof HTMLElement && tools?.contains(el) && !menuOpen && !el.matches(":focus-visible")) el.blur();
  }
  /** Only real moves: lyrics sliding under a still pointer can look like one. */
  let pointerAt = "";
  function moved(e: PointerEvent) {
    const at = `${e.screenX},${e.screenY}`;
    if (at !== pointerAt) wake();
    pointerAt = at;
  }
  $effect(() => {
    wake();
    return () => clearTimeout(hideTimer);
  });

  function leave() {
    if (full) void appWindow.setFullscreen(false);
    else onclose();
  }

  function onkeydown(e: KeyboardEvent) {
    // A menu or window open above the view closes first, and marks the key as used.
    if (e.key === "Escape" && !e.defaultPrevented) {
      e.preventDefault();
      leave();
    }
  }

  function more(e: MouseEvent) {
    menu.show(e, [
      { label: full ? t("Leave full screen") : t("Full screen"), icon: full ? "collapse" : "expand", run: () => void appWindow.setFullscreen(!full) },
      ...(track ? [{ ...likes.entry(likeable(track)), divider: false }, playlists.entry(likeable(track))] : []),
      { label: t("Queue"), icon: "queue", run: onqueue },
      { label: t("Lyrics in the side panel"), icon: "lyrics", run: onlyrics },
      { label: t("Close (Esc)"), icon: "down", divider: true, run: onclose },
    ]);
  }

  // Leaving the view leaves full screen too.
  $effect(() => () => {
    if (appWindow.fullscreen) void appWindow.setFullscreen(false);
  });
</script>

<svelte:window {onkeydown} />

<section
  class="stage"
  class:full
  class:covered={lyricsStore.picking || lyricsStore.sharing}
  aria-label={t("Now playing")}
  onpointermove={moved}
  onpointerdown={wake}
  onfocusin={wake}
  style={lyricVars}
  style:--tint={tint}
  style:--c1={colours[0] ?? null}
  style:--c2={colours[1] ?? colours[0] ?? null}
  style:--c3={colours[2] ?? colours[1] ?? colours[0] ?? null}
  data-backdrop={backdrop}
>
  {#if backdrop !== "glow" && backdrop !== "plain"}
    <div class="backdrop {backdrop}" aria-hidden="true">
      {#if backdrop === "aurora"}<span></span><span></span><span></span>{/if}
    </div>
  {/if}
  <div class="tools" class:asleep={!awake} bind:this={tools}>
    <div class="tab-strip scene-switch" role="radiogroup" aria-label={t("Song view")}>
      {#each scenes as s (s.value)}
        <button role="radio" aria-checked={scene === s.value} class:selected={scene === s.value} onclick={() => onscene(s.value)}
          >{t(s.label)}</button
        >
      {/each}
    </div>
    <LyricsOptions look={lyricsLook} onlook={onlyricslook} stage />
    <button
      class="round"
      title={full ? t("Leave full screen (Esc)") : t("Full screen")}
      aria-label={full ? t("Leave full screen") : t("Full screen")}
      onclick={() => void appWindow.setFullscreen(!full)}><Icon name={full ? "collapse" : "expand"} size={18} /></button
    >
    <button class="round" title={t("More")} aria-label={t("More")} aria-haspopup="menu" onclick={more}
      ><Icon name="more" size={18} /></button
    >
  </div>

  {#if track}
    <div class="body" class:wordless>
      <div class="now">
        <!-- A video's thumbnail is wide: show it whole rather than cropped to a square. -->
        {#if scene === "vinyl"}
          <div class="art scene" style:view-transition-name="now-cover"><Vinyl {track} {playing} {clock} {albumMs} onseek={(ms) => void player.seek(ms)} /></div>
        {:else if scene === "cassette"}
          <div class="art scene wide" style:view-transition-name="now-cover"><Cassette {track} {playing} {clock} /></div>
        {:else if scene === "dot"}
          <div class="art scene" style:view-transition-name="now-cover"><DotDisplay {track} {playing} {clock} /></div>
        {:else}
          <div class="art" style:view-transition-name="now-cover"><Cover art={track.art} url={track.art_url} fallback={songFallback(track)} size="fill" fit="natural" label={track.album ?? ""} /></div>
        {/if}
        <div class="names">
          <h1>{track.title}</h1>
          <div class="by">
            <p class="artist">{track.artist}</p>
            <Heart song={likeable(track)} title={track.title} size={22} keys="F" />
          </div>
          {#if wordless}
            <p class="note">{lyricsStore.lyrics?.instrumental ? t("Instrumental") : t("No lyrics for this song")}</p>
          {/if}
        </div>
      </div>
      <div class="words" aria-hidden={wordless}>
        <LyricsView size="stage" look={lyricsLook} onlook={onlyricslook} />
      </div>
    </div>
  {:else}
    <p class="nothing">{t("Nothing playing.")}</p>
  {/if}
</section>

<style>
  /* Fills the page area of the window; the sidebar, title bar and player bar stay. */
  .stage {
    grid-area: content;
    position: relative;
    z-index: 20;
    container-type: inline-size;
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow: hidden;
    /* Dark in every theme. Melo's style is solid; Liquid Glass lets the cover's glow through. */
    background:
      radial-gradient(
        ellipse at 28% 40%,
        color-mix(in srgb, var(--tint, var(--stage-tint-fallback)) var(--stage-tint-mix), var(--stage-bg)) 0%,
        var(--stage-bg) 62%
      ),
      var(--stage-bg);
    /* Liquid Glass blurs the page under this away; Melo's style is solid and has no blur. */
    backdrop-filter: var(--float-blur);
    color: var(--stage-fg);
    animation: rise var(--duration-normal) var(--ease-emphasized);
  }

  /* Backdrops other than the glow paint on their own layer, under everything else. */
  .stage:not([data-backdrop="glow"]) {
    background: var(--stage-bg);
  }

  /* Under the lyrics picker it is dimmed anyway, so it goes solid instead of blurred:
     two blurred layers stacked under a full-screen one made WebView2 leave both out of
     the picture. */
  .stage.covered {
    backdrop-filter: none;
    background-color: var(--surface-solid);
  }

  .backdrop {
    position: absolute;
    inset: 0;
    z-index: -1;
    overflow: hidden;
    pointer-events: none;
    /* Each colour, mixed into the page as much as the glow would be. */
    --m1: color-mix(in oklab, var(--c1, var(--tint, var(--stage-tint-fallback))) var(--stage-tint-mix), var(--stage-bg));
    --m2: color-mix(in oklab, var(--c2, var(--tint, var(--stage-tint-fallback))) var(--stage-tint-mix), var(--stage-bg));
    --m3: color-mix(in oklab, var(--c3, var(--tint, var(--stage-tint-fallback))) var(--stage-tint-mix), var(--stage-bg));
    transition: --m1 var(--duration-slow), --m2 var(--duration-slow), --m3 var(--duration-slow);
  }

  /* Three soft shapes drifting slowly, each its own speed so they never line up. */
  .aurora span {
    position: absolute;
    width: var(--backdrop-aurora-size);
    aspect-ratio: 1;
    border-radius: 50%;
    opacity: var(--backdrop-aurora-opacity);
    will-change: transform;
    animation: drift var(--backdrop-aurora-speed) ease-in-out infinite alternate;
  }

  .aurora span:nth-child(1) {
    left: -12%;
    top: -18%;
    background: radial-gradient(closest-side, var(--m1), transparent);
  }

  .aurora span:nth-child(2) {
    right: -16%;
    top: 10%;
    background: radial-gradient(closest-side, var(--m2), transparent);
    animation-duration: calc(var(--backdrop-aurora-speed) * 1.3);
    animation-direction: alternate-reverse;
  }

  .aurora span:nth-child(3) {
    left: 18%;
    bottom: -30%;
    background: radial-gradient(closest-side, var(--m3), transparent);
    animation-duration: calc(var(--backdrop-aurora-speed) * 0.8);
  }

  @keyframes drift {
    0% {
      transform: translate(0, 0) scale(1);
    }
    50% {
      transform: translate(14%, 10%) scale(1.15);
    }
    100% {
      transform: translate(-8%, 16%) scale(0.95);
    }
  }

  :global(:root[data-motion="off"]) .aurora span {
    animation: none;
  }

  @media (prefers-reduced-motion: reduce) {
    .aurora span {
      animation: none;
    }
  }

  /* A still blend of the three colours from the corners. */
  .mesh {
    background:
      radial-gradient(at 0% 0%, var(--m1), transparent var(--backdrop-mesh-spread)),
      radial-gradient(at 100% 20%, var(--m2), transparent var(--backdrop-mesh-spread)),
      radial-gradient(at 40% 100%, var(--m3), transparent var(--backdrop-mesh-spread));
  }

  /* The cover's colour, evenly, under film grain. */
  .grain {
    background: linear-gradient(160deg, var(--m1), var(--stage-bg));
  }

  .grain::after {
    content: "";
    position: absolute;
    inset: 0;
    background-image: var(--backdrop-grain);
    opacity: var(--backdrop-grain-opacity);
    mix-blend-mode: overlay;
  }

  /* Full screen: only the background, the cover, the names and the lyrics. */
  .stage.full {
    position: fixed;
    inset: 0;
    z-index: 200;
    animation: none;
  }

  /* Opening from the player bar, the cover morphs into place instead. */
  :global(:root[data-vt="stage"]) .stage {
    animation: none;
  }

  @keyframes rise {
    from {
      transform: translateY(16px);
      opacity: 0;
    }
  }

  .tools {
    position: absolute;
    top: var(--space-4);
    right: var(--space-5);
    z-index: 2;
    display: flex;
    gap: var(--space-2);
  }

  .tools {
    transition: opacity var(--duration-normal) var(--ease-standard);
  }

  /* Hidden, but a control with the keyboard focus, or a menu open from them, is shown. */
  .tools.asleep:not(:has(:focus-visible, [aria-expanded="true"])) {
    opacity: 0;
    pointer-events: none;
  }

  .scene-switch {
    align-self: center;
  }

  .round {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    padding: 0;
    border: none;
    border-radius: var(--radius-round);
    background: var(--stage-chip);
    color: var(--stage-fg);
    cursor: pointer;
  }

  .round:hover {
    background: var(--stage-chip-hover);
  }

  .body {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.25fr);
    grid-template-rows: minmax(0, 1fr);
    gap: var(--space-7);
    padding: 0 var(--space-7);
    transition:
      grid-template-columns var(--spring-gentle-ms) var(--spring-gentle),
      gap var(--spring-gentle-ms) var(--spring-gentle);
  }

  /* No words: the lyrics column closes, so the cover ends up in the middle. */
  .body.wordless {
    grid-template-columns: minmax(0, 1fr) minmax(0, 0fr);
    gap: 0;
  }

  .words {
    transition: opacity var(--duration-normal) var(--ease-standard);
  }

  .wordless .words {
    opacity: 0;
    visibility: hidden;
  }

  .wordless .art {
    width: min(60%, 50vh);
  }

  .wordless .art.scene {
    width: min(70%, 56vh);
  }

  .wordless .art.wide {
    width: min(80%, 76vh);
  }

  .note {
    margin: var(--space-2) 0 0;
    font-size: var(--text-sm);
    color: var(--stage-fg-faint);
  }

  .now {
    align-self: center;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-4);
    min-width: 0;
    max-height: 100%;
    text-align: center;
  }

  .art {
    width: min(70%, 46vh);
  }

  .art.scene {
    width: min(84%, 52vh);
  }

  .art.wide {
    width: min(92%, 70vh);
  }

  .art :global(.cover) {
    background: transparent;
  }

  .art :global(.cover img) {
    border-radius: var(--radius-card);
    box-shadow: var(--shadow-art);
  }

  .names {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    min-width: 0;
    max-width: 100%;
  }

  .by {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    max-width: 100%;
  }

  h1 {
    margin: 0;
    font-family: var(--font-display);
    font-size: var(--text-2xl);
    font-weight: var(--weight-bold);
    line-height: 1.15;
    overflow-wrap: anywhere;
  }

  .artist {
    margin: 0;
    font-size: var(--text-lg);
    color: var(--stage-fg-dim);
  }

  .words {
    min-height: 0;
    mask-image: linear-gradient(transparent, #000 18%, #000 80%, transparent);
  }

  .nothing {
    margin: auto;
    color: var(--stage-fg-faint);
  }

  /* Narrow: a small cover beside the names, the lyrics across the whole width. */
  @container (max-width: 900px) {
    .body {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: auto minmax(0, 1fr);
      gap: var(--space-4);
      padding: var(--space-5) var(--space-5) 0;
    }

    .now {
      flex-direction: row;
      align-self: start;
      text-align: left;
      padding-right: 96px;
    }

    .art {
      flex: none;
      width: 72px;
    }

    h1 {
      font-size: var(--text-xl);
    }

    .artist {
      font-size: var(--text-md);
    }
  }

  /* Narrow and without words: the cover big in the middle, as wide. */
  @container (max-width: 900px) {
    .body.wordless {
      grid-template-rows: minmax(0, 1fr) 0;
    }

    .wordless .now {
      flex-direction: column;
      align-self: center;
      text-align: center;
      padding-right: 0;
    }

    .wordless .art {
      width: min(70%, 46vh);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .stage {
      animation: none;
    }
  }
</style>
