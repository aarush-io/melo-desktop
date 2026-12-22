<script lang="ts">
  // Shares a few lines of a song as a picture: pick up to four lines, a design and a shape,
  // then copy it or save it. The picture shown is the one that is shared.
  import { onDestroy, untrack } from "svelte";
  import { savePicture } from "../lib/api";
  import { t } from "../lib/i18n.svelte";
  import { lyricsStore } from "../lib/lyrics.svelte";
  import { lineAt, shape } from "../lib/lyrics-shape";
  import { coverPicture, trackColour } from "../lib/palette";
  import { playerStore } from "../lib/player.svelte";
  import { romanize } from "../lib/romanize";
  import { drawCard, MOST_LINES, pickRun, type CardDesign, type CardShape } from "../lib/share-card";
  import type { LyricsLatin } from "../lib/types";
  import Icon from "./Icon.svelte";

  /** Latin letters, when the song view shows them. */
  let { latin = "off" }: { latin?: LyricsLatin } = $props();

  const designs: { value: CardDesign; label: string }[] = [
    { value: "glow", label: "Glow" },
    { value: "glass", label: "Glass" },
    { value: "dots", label: "Dots" },
    { value: "ink", label: "Ink" },
  ];
  const shapes: { value: CardShape; label: string }[] = [
    { value: "portrait", label: "Portrait" },
    { value: "square", label: "Square" },
  ];

  // Kept from when it opened, so the picture stays the same if the song moves on.
  let song = $state<{ title: string; artist: string } | null>(null);
  let lines = $state<string[]>([]);
  let run = $state<[number, number] | null>(null);
  let design = $state<CardDesign>("glow");
  let cardShape = $state<CardShape>("portrait");
  let colour = $state<string | null>(null);
  let cover = $state.raw<HTMLImageElement | null>(null);
  let note = $state<{ ok: boolean; text: string } | null>(null);
  let busy = $state(false);
  let canvas: HTMLCanvasElement | undefined = $state();
  let list: HTMLElement | undefined = $state();
  let dialog: HTMLElement | undefined = $state();
  let ticket = 0;

  $effect(() => {
    // Once each time it opens: what it reads changes as the song plays.
    if (lyricsStore.sharing) untrack(open);
  });

  function open() {
    const mine = ++ticket;
    const track = $state.snapshot(playerStore.state.track);
    const found = $state.snapshot(lyricsStore.lyrics);
    if (!track || !found) {
      lyricsStore.sharing = false;
      return;
    }
    const show = (s: string) => (latin === "instead" ? romanize(s) : s);
    const shaped = shape(found.synced, lyricsStore.offset).lines;
    lines = shaped.length
      ? shaped.map((l) => show(l.text || l.background || ""))
      : (found.plain ?? "").split("\n").map((l) => show(l.trim())).filter(Boolean);
    const at = shaped.length ? Math.max(0, lineAt(shaped, playerStore.state.position_ms)) : 0;
    run = lines.length ? [at, at] : null;
    song = { title: track.title, artist: track.artist };
    const pack = document.documentElement.dataset.pack;
    const style = document.documentElement.dataset.style;
    design = pack === "neo-brutalism" ? "ink" : style === "dot" ? "dots" : style === "liquid_glass" ? "glass" : "glow";
    note = null;
    cover = null;
    colour = null;
    void trackColour(track).then((c) => mine === ticket && (colour = c)).catch(() => {});
    void coverPicture(track).then((img) => mine === ticket && (cover = img));
    requestAnimationFrame(() => {
      dialog?.focus();
      list?.querySelector(".picked")?.scrollIntoView({ block: "center" });
    });
  }

  $effect(() => {
    if (!canvas || !song || !run || !dialog) return;
    const css = getComputedStyle(dialog);
    const title = dialog.querySelector("h2");
    const card = {
      ...song,
      lines: lines.slice(run[0], run[1] + 1),
      design,
      shape: cardShape,
      colour,
      cover,
      coverSize: [cover?.naturalWidth || 1, cover?.naturalHeight || 1] as [number, number],
      display: title ? getComputedStyle(title).fontFamily : css.fontFamily,
      sans: css.fontFamily,
    };
    const target = canvas;
    drawCard(target, card);
    // Again once the faces are ready, if they were not.
    void Promise.all([document.fonts.load(`800 48px ${card.display}`), document.fonts.load(`700 48px ${card.sans}`)])
      .then(() => canvas === target && drawCard(target, card))
      .catch(() => {});
  });

  let noteTimer: ReturnType<typeof setTimeout> | undefined;
  onDestroy(() => clearTimeout(noteTimer));
  function say(ok: boolean, text: string) {
    note = { ok, text };
    clearTimeout(noteTimer);
    noteTimer = setTimeout(() => (note = null), 4000);
  }

  const picture = () =>
    new Promise<Blob>((done, fail) => canvas?.toBlob((b) => (b ? done(b) : fail(new Error("no picture"))), "image/png"));

  async function copy() {
    busy = true;
    try {
      await navigator.clipboard.write([new ClipboardItem({ "image/png": picture() })]);
      say(true, t("Copied. Paste it anywhere"));
    } catch (e) {
      say(false, t("Could not copy the picture: {error}", { error: String(e) }));
    } finally {
      busy = false;
    }
  }

  async function save() {
    busy = true;
    try {
      const name = `${song?.artist ?? ""} - ${song?.title ?? "Melo"}`.replace(/[\\/:*?"<>|\n]+/g, " ").trim().slice(0, 90);
      if (await savePicture(await picture(), `${name}.png`)) say(true, t("Saved"));
    } catch (e) {
      say(false, t("Could not save the picture: {error}", { error: String(e) }));
    } finally {
      busy = false;
    }
  }

  function close() {
    ticket++;
    lyricsStore.sharing = false;
  }

  function onkeydown(e: KeyboardEvent) {
    if (lyricsStore.sharing && e.key === "Escape") {
      e.preventDefault();
      close();
    }
  }
</script>

<svelte:window onkeydowncapture={onkeydown} />

{#if lyricsStore.sharing && song}
  <div class="scrim" role="presentation" onpointerdown={(e) => e.target === e.currentTarget && close()}>
    <div class="dialog" role="dialog" aria-modal="true" aria-label={t("Share lyrics")} tabindex="-1" bind:this={dialog}>
      <header>
        <div class="titles">
          <h2>{t("Share lyrics")}</h2>
          <p>{t("Pick up to {n} lines", { n: MOST_LINES })}</p>
        </div>
        <button class="icon-button" title={t("Close")} aria-label={t("Close")} onclick={close}><Icon name="close" size={18} /></button>
      </header>
      <div class="body">
        <div class="lines" bind:this={list}>
          {#each lines as line, i (i)}
            {@const on = !!run && i >= run[0] && i <= run[1]}
            <button dir="auto" class:picked={on} aria-pressed={on} onclick={() => (run = pickRun(run, i))}>{line}</button>
          {/each}
        </div>
        <div class="side">
          <div class="frame">
            {#if run}
              <canvas bind:this={canvas} aria-label={t("The picture")}></canvas>
            {:else}
              <p>{t("Pick a line to see the picture.")}</p>
            {/if}
          </div>
          <div class="choices">
            <div class="tab-strip" role="radiogroup" aria-label={t("Design")}>
              {#each designs as d (d.value)}
                <button role="radio" aria-checked={design === d.value} onclick={() => (design = d.value)}>{t(d.label)}</button>
              {/each}
            </div>
            <div class="tab-strip" role="radiogroup" aria-label={t("Shape")}>
              {#each shapes as s (s.value)}
                <button role="radio" aria-checked={cardShape === s.value} onclick={() => (cardShape = s.value)}>{t(s.label)}</button>
              {/each}
            </div>
          </div>
        </div>
      </div>
      <footer>
        <span class="note" class:bad={note && !note.ok} role="status">{note?.text ?? ""}</span>
        <button class="secondary" disabled={!run || busy} onclick={save}>{t("Save picture")}</button>
        <button class="primary" disabled={!run || busy} onclick={copy}>{t("Copy picture")}</button>
      </footer>
    </div>
  </div>
{/if}

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 250;
    display: grid;
    place-items: center;
    padding: var(--space-6);
    background: var(--scrim);
  }

  .dialog {
    display: flex;
    flex-direction: column;
    width: min(880px, 100%);
    height: min(660px, 100%);
    overflow: hidden;
    border: var(--border-width) solid var(--border);
    border-radius: var(--radius-lg);
    /* Solid, not blurred: see `.stage.covered` in NowPlaying. */
    background: var(--surface-solid);
    box-shadow: var(--shadow-dialog), var(--rim);
    color: var(--text-primary);
    outline: none;
  }

  header,
  footer {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-4) var(--space-5);
  }

  .titles {
    flex: 1;
  }

  h2,
  .titles p {
    margin: 0;
  }

  h2 {
    font-family: var(--font-display);
    font-size: var(--text-lg);
  }

  .titles p,
  .frame p {
    color: var(--text-muted);
    font-size: var(--text-sm);
  }

  .body {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.1fr);
    flex: 1;
    min-height: 0;
    border-block: var(--border-width) solid var(--border);
  }

  .lines {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: var(--space-3);
    overflow-y: auto;
    border-right: var(--border-width) solid var(--border);
  }

  .lines button {
    flex: none;
    padding: var(--space-2) var(--space-3);
    border: none;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text-secondary);
    font: inherit;
    text-align: start;
    cursor: pointer;
  }

  .lines button:hover {
    background: var(--surface-2);
  }

  .lines button.picked {
    background: var(--selected-bg);
    color: var(--on-selected);
    font-weight: var(--weight-medium);
  }

  .side {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    min-height: 0;
    padding: var(--space-4);
  }

  .frame {
    display: grid;
    flex: 1;
    place-items: center;
    min-height: 0;
  }

  canvas {
    max-width: 100%;
    max-height: 100%;
    min-height: 0;
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-raised);
  }

  .choices {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: var(--space-2);
  }

  .note {
    flex: 1;
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .note.bad {
    color: var(--danger);
  }
</style>
