<script lang="ts">
  // The mini-player window: the song playing and its controls, on top of other windows. Four
  // styles: a thin bar, a card with the cover, a turning record, and the line being sung.
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { isTauri } from "@tauri-apps/api/core";
  import Cover from "../components/Cover.svelte";
  import Icon from "../components/Icon.svelte";
  import MiniLyrics from "../components/MiniLyrics.svelte";
  import Vinyl from "../components/scenes/Vinyl.svelte";
  import { getSettings, miniPlayer, player, setMiniStyle } from "../lib/api";
  import { createClock } from "../lib/clock";
  import { songFallback } from "../lib/cover-fallback";
  import { t, setLanguage } from "../lib/i18n.svelte";
  import { MINI_STYLES, miniStyleOf } from "../lib/mini";
  import { applyMotion } from "../lib/motion";
  import { trackColour } from "../lib/palette";
  import { playerStore } from "../lib/player.svelte";
  import { cardColours } from "../lib/share-card";
  import { applyTheme } from "../lib/theme";
  import type { LyricsLatin } from "../lib/types";

  const s = $derived(playerStore.state);
  const track = $derived(s.track);
  const playing = $derived(s.status === "playing");
  const fill = $derived(track?.duration_ms ? Math.min(100, (s.position_ms / track.duration_ms) * 100) : 0);

  // The window was made for this style, and says so in its address.
  let style = $state(miniStyleOf(new URLSearchParams(location.search).get("style")));
  let latin = $state<LyricsLatin>("off");
  const following = $derived(MINI_STYLES[(MINI_STYLES.findIndex((m) => m.id === style) + 1) % MINI_STYLES.length]!);

  function change() {
    const next = following.id;
    void setMiniStyle(next)
      .then(() => (style = next))
      .catch(() => {});
  }

  const clock = createClock();
  $effect(() => clock.sync(s.position_ms, playing));

  // All but the bar take the cover's colour, dark enough for white words.
  const art = $derived(track?.art ?? null);
  const artWeb = $derived(track?.art_url ?? null);
  let cover = $state<string | null>(null);
  $effect(() => {
    if (!art && !artWeb) {
      cover = null;
      return;
    }
    let stale = false;
    void trackColour({ art, art_url: artWeb })
      .then((hex) => !stale && (cover = hex))
      .catch(() => {});
    return () => (stale = true);
  });
  const colours = $derived(cardColours("glow", cover));

  onMount(() => {
    getSettings()
      .then((settings) => {
        applyTheme(settings.theme);
        applyMotion(settings.motion);
        setLanguage(settings.language);
        latin = settings.lyrics_stage.latin;
      })
      .catch(() => {});
    const disconnect = playerStore.connect();
    return () => void disconnect.then((d) => d());
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.code === "Space" && !(e.target instanceof HTMLButtonElement)) {
      e.preventDefault();
      void player.toggle();
    } else if (e.key === "Escape") {
      void miniPlayer(false);
    }
  }

  /** Anywhere that is not a control moves the window. */
  function onpointerdown(e: PointerEvent) {
    if (e.button !== 0 || !isTauri() || (e.target as Element).closest('button, [role="slider"]')) return;
    void getCurrentWindow().startDragging();
  }
</script>

<svelte:window {onkeydown} />

{#snippet names()}
  <div class="meta">
    <span class="title">{track?.title ?? t("Nothing playing")}</span>
    <span class="artist">{track?.artist ?? ""}</span>
  </div>
{/snippet}

{#snippet controls()}
  <div class="controls">
    <button class="icon" title={t("Previous")} aria-label={t("Previous")} disabled={!track} onclick={() => player.previous()}
      ><Icon name="previous" size={18} /></button
    >
    <button
      class="play"
      title={playing ? t("Pause") : t("Play")}
      aria-label={playing ? t("Pause") : t("Play")}
      disabled={s.queue_len === 0}
      onclick={() => player.toggle()}
      >{#if s.loading}<span class="spinner" aria-label={t("Loading")}></span>{:else}<Icon
          name={playing ? "pause" : "play"}
          size={18}
        />{/if}</button
    >
    <button class="icon" title={t("Next")} aria-label={t("Next")} disabled={!track} onclick={() => player.next()}
      ><Icon name="next" size={18} /></button
    >
  </div>
{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<main
  class="mini {style}"
  {onpointerdown}
  style:--mini-bg={colours.background}
  style:--mini-deep={colours.deep}
  style:--mini-text={colours.text}
  style:--mini-soft={colours.soft}
>
  {#if style === "record" && track}
    <div class="record"><Vinyl {track} {playing} {clock} onseek={(ms) => void player.seek(ms)} /></div>
    {@render names()}
    {@render controls()}
  {:else if style === "lyrics"}
    <MiniLyrics {latin} />
    <div class="foot">
      {@render names()}
      {@render controls()}
    </div>
  {:else}
    <div class="art">
      {#if track}
        <Cover
          art={track.art}
          url={track.art_url}
          fallback={songFallback(track)}
          size={style === "bar" ? 52 : "fill"}
          label={track.album ?? ""}
        />
      {:else}
        <span class="empty"><Icon name="note" size={24} /></span>
      {/if}
    </div>
    {@render names()}
    {@render controls()}
  {/if}
  <div class="window">
    <button
      class="icon small"
      title={t("Change to {style}", { style: t(following.label) })}
      aria-label={t("Change to {style}", { style: t(following.label) })}
      onclick={change}><Icon name="palette" size={14} /></button
    >
    <button
      class="icon small"
      title={t("Back to the full window (Esc)")}
      aria-label={t("Back to the full window (Esc)")}
      onclick={() => miniPlayer(false)}><Icon name="expand" size={14} /></button
    >
  </div>
  <div class="progress" role="progressbar" aria-label={t("Song position")} aria-valuenow={Math.round(fill)} aria-valuemin={0} aria-valuemax={100}>
    <span style:width="{fill}%"></span>
  </div>
</main>

<style>
  :global(html),
  :global(body) {
    overflow: hidden;
  }

  .mini {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    height: 100vh;
    padding: var(--space-4);
    box-sizing: border-box;
    overflow: hidden;
    background: linear-gradient(160deg, var(--mini-bg), var(--mini-deep));
    color: var(--mini-text);
    user-select: none;
  }

  .bar {
    --mini-text: var(--text-primary) !important;
    --mini-soft: var(--text-muted) !important;
    flex-direction: row;
    align-items: center;
    padding: var(--space-3);
    border: var(--border-width) solid var(--border);
    background: var(--surface-1);
  }

  .art,
  .record {
    flex: none;
  }

  .art :global(.cover),
  .empty {
    border-radius: var(--radius-md);
  }

  .card .art {
    aspect-ratio: 1;
  }

  .card .art :global(.cover) {
    width: 100%;
    height: 100%;
  }

  .record {
    width: 100%;
  }

  .empty {
    display: grid;
    place-items: center;
    width: 52px;
    height: 52px;
    background: var(--surface-3);
    color: var(--text-muted);
  }

  .card .empty,
  .record .empty {
    width: 100%;
    height: 100%;
  }

  .meta {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  .card .meta,
  .record .meta {
    text-align: center;
  }

  .title,
  .artist {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .title {
    font-weight: var(--weight-medium);
  }

  .artist {
    color: var(--mini-soft);
    font-size: var(--text-sm);
  }

  .controls {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    gap: var(--space-2);
  }

  /* Lyrics: the words take the room there is, and the rest sits under them. */
  .lyrics > :global(.mini-lyrics) {
    flex: 1;
    --ly-sung: var(--mini-text);
    --ly-soon: color-mix(in srgb, var(--mini-text) 62%, transparent);
  }

  .foot {
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }

  .foot .title {
    font-size: var(--text-sm);
  }

  .foot .artist {
    font-size: var(--text-xs);
  }

  button {
    display: grid;
    place-items: center;
    padding: 0;
    border: none;
    border-radius: var(--radius-pill);
    background: transparent;
    color: var(--mini-text);
    cursor: pointer;
  }

  button:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .icon {
    width: 30px;
    height: 30px;
  }

  .icon.small {
    width: 24px;
    height: 24px;
  }

  .icon:not(:disabled):hover {
    background: color-mix(in srgb, var(--mini-text) 14%, transparent);
  }

  .play {
    width: 36px;
    height: 36px;
    background: var(--mini-text);
    color: var(--mini-deep);
  }

  .bar .play {
    color: var(--surface-1);
  }

  /* The window's own buttons: over the corner, when the pointer or the keyboard is here. */
  .window {
    position: absolute;
    top: var(--space-2);
    right: var(--space-2);
    display: flex;
    gap: 2px;
    padding: 2px;
    border-radius: var(--radius-pill);
    background: var(--mini-deep);
    opacity: 0;
    transition: opacity var(--duration-fast) var(--ease-standard);
  }

  .mini:hover .window,
  .window:focus-within {
    opacity: 1;
  }

  /* The bar has no spare corner, so they have a place of their own. */
  .bar .window {
    position: static;
    flex-direction: column;
    background: transparent;
    opacity: 1;
  }

  .progress {
    position: absolute;
    inset: auto 0 0;
    height: 3px;
    background: color-mix(in srgb, var(--mini-text) 18%, transparent);
  }

  .progress span {
    display: block;
    height: 100%;
    background: var(--mini-text);
  }

  .bar .progress span {
    background: var(--selected-bg);
  }
</style>
