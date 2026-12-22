<script lang="ts">
  // The desktop lyrics window: the line being sung over whatever is on the screen. Unlocked it
  // shows a panel to drag and a few buttons; locked, only the words, and clicks go through it.
  import { onMount } from "svelte";
  import { isTauri } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import Icon from "../components/Icon.svelte";
  import SungWords from "../components/SungWords.svelte";
  import { changeDesktopLyrics, desktopLyricsMoved, getDesktopLyrics, getSettings, onDesktopLyrics } from "../lib/api";
  import { currentLine } from "../lib/current-line.svelte";
  import { DESKTOP_LYRICS, desktopShades, type DesktopLyrics } from "../lib/desktop-lyrics";
  import { applyFont } from "../lib/fonts";
  import { setLanguage, t } from "../lib/i18n.svelte";
  import { isRtl } from "../lib/lyrics-shape";
  import { applyMotion } from "../lib/motion";
  import { trackColour } from "../lib/palette";
  import { playerStore } from "../lib/player.svelte";
  import type { LyricsLatin } from "../lib/types";

  document.documentElement.dataset.floating = "";

  let look = $state<DesktopLyrics>({ ...DESKTOP_LYRICS });
  let latin = $state<LyricsLatin>("off");
  const now = currentLine(() => latin);

  const art = $derived(playerStore.state.track?.art ?? null);
  const artWeb = $derived(playerStore.state.track?.art_url ?? null);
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
  const shades = $derived(desktopShades(look.colour, cover));

  function dress() {
    getSettings()
      .then((s) => {
        applyMotion(s.motion);
        setLanguage(s.language);
        void applyFont(s.font);
        latin = s.lyrics_stage.latin;
      })
      .catch(() => {});
  }

  onMount(() => {
    dress();
    void getDesktopLyrics()
      .then((l) => (look = l))
      .catch(() => {});
    const stops: Promise<() => void>[] = [playerStore.connect(), onDesktopLyrics((l) => (look = l))];
    let timer: ReturnType<typeof setTimeout> | undefined;
    if (isTauri()) {
      stops.push(listen("settings://changed", dress));
      // Where it is dragged to is kept once it stops.
      stops.push(
        getCurrentWindow().onMoved(() => {
          clearTimeout(timer);
          timer = setTimeout(() => void desktopLyricsMoved().catch(() => {}), 500);
        }),
      );
    }
    return () => {
      clearTimeout(timer);
      for (const s of stops) void s.then((stop) => stop());
    };
  });

  function change(what: Partial<DesktopLyrics>) {
    changeDesktopLyrics(what)
      .then((l) => (look = l))
      .catch(() => {});
  }

  function onpointerdown(e: PointerEvent) {
    if (e.button !== 0 || look.locked || !isTauri() || (e.target as Element).closest("button")) return;
    void getCurrentWindow().startDragging();
  }

  /** Long lines are set smaller, so they fit in two rows. */
  const fit = (text: string) => ([...text].length > 90 ? 0.66 : [...text].length > 64 ? 0.82 : 1);
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<main
  class:locked={look.locked}
  {onpointerdown}
  style:--k={look.size / 100}
  style:--ly-sung={shades.sung}
  style:--ly-soon={shades.soon}
  style:--edge={shades.edge}
>
  <div class="tools">
    {#if !look.locked}
      <button title={t("Smaller")} aria-label={t("Smaller")} disabled={look.size <= 60} onclick={() => change({ size: look.size - 10 })}
        >A−</button
      >
      <button title={t("Bigger")} aria-label={t("Bigger")} disabled={look.size >= 200} onclick={() => change({ size: look.size + 10 })}
        >A+</button
      >
      <button onclick={() => change({ locked: true })}>{t("Lock in place")}</button>
      <button title={t("Turn off desktop lyrics")} aria-label={t("Turn off desktop lyrics")} onclick={() => change({ on: false })}
        ><Icon name="close" size={16} /></button
      >
    {/if}
  </div>
  <div class="words">
    {#if now.line}
      {@const line = now.line}
      {#key line.index}
        <!-- The outline is a copy behind the words: a stroke would cover the fill itself. -->
        <p dir="auto" style:--fit={fit(line.text)} style:--ly-way={isRtl(line.text) ? "-90deg" : null}>
          <span class="edge" aria-hidden="true">{line.text}</span>
          <span class="fill"><SungWords words={now.words} /></span>
        </p>
      {/key}
    {:else if !look.locked}
      <p class="hint">
        {now.timed || !playerStore.state.track ? t("Drag me where you want lyrics, then lock me") : t("No timed lyrics for this song")}
      </p>
    {/if}
  </div>
</main>

<style>
  /* Every window loads this file, so it is only for the one that says it floats. */
  :global(html[data-floating]),
  :global(html[data-floating] body) {
    overflow: hidden;
    background: transparent;
  }

  main {
    display: flex;
    flex-direction: column;
    height: 100vh;
    padding: var(--space-2);
    border: 1px dashed rgb(255 255 255 / 34%); /* token-ok: over the desktop, not in a style */
    border-radius: var(--radius-lg);
    background: rgb(16 16 18 / 62%); /* token-ok: over the desktop, not in a style */
    cursor: move;
    user-select: none;
  }

  main.locked {
    border-color: transparent;
    background: transparent;
  }

  .tools {
    display: flex;
    flex: none;
    justify-content: center;
    gap: var(--space-1);
    height: 28px;
  }

  button {
    display: grid;
    place-items: center;
    min-width: 32px;
    padding: 0 var(--space-3);
    border: none;
    border-radius: var(--radius-pill);
    background: rgb(255 255 255 / 14%); /* token-ok: over the desktop, not in a style */
    color: white;
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    cursor: pointer;
  }

  button:hover:not(:disabled) {
    background: rgb(255 255 255 / 26%); /* token-ok: over the desktop, not in a style */
  }

  button:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .words {
    display: grid;
    flex: 1;
    place-items: center;
    min-height: 0;
    overflow: hidden;
  }

  p {
    display: grid;
    margin: 0;
    padding: 0.1em 0.3em 0.16em;
    font-family: var(--font-display);
    font-size: calc(36px * var(--k) * var(--fit, 1));
    font-weight: var(--weight-bold);
    line-height: 1.22;
    text-align: center;
    text-wrap: balance;
    animation: arrive var(--duration-normal) var(--ease-standard);
    --lyrics-glow-strength: 0%;
    --lyrics-shine: 0%;
  }

  .edge,
  .fill {
    grid-area: 1 / 1;
  }

  .edge {
    color: var(--edge);
    -webkit-text-stroke: 0.13em var(--edge);
    text-shadow: 0 0.04em 0.22em var(--edge);
  }

  .hint {
    color: white;
    font-size: calc(20px * var(--k));
  }

  @keyframes arrive {
    from {
      opacity: 0;
    }
  }

  :global(:root[data-motion="off"]) p {
    animation: none;
  }
</style>
