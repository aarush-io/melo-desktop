<script lang="ts">
  // The lyrics menu: fix this song's timing (nudge, or tap when a line starts), pick other
  // lyrics, and set the text size and alignment for this place (panel or song view).
  import { t } from "../lib/i18n.svelte";
  import { describe, lyricsStore, NUDGE_MS } from "../lib/lyrics.svelte";
  import { changeDesktopLyrics } from "../lib/api";
  import { settingsDialog } from "../lib/settings-dialog.svelte";
  import type { LyricsLook } from "../lib/types";
  import Icon from "./Icon.svelte";

  let {
    look,
    onlook,
    up = false,
    stage = false,
  }: {
    look: LyricsLook;
    onlook: (look: LyricsLook) => void;
    /** Opens upwards, for a button near the bottom of the window. */
    up?: boolean;
    /** On the dark song view. */
    stage?: boolean;
  } = $props();

  const latins = [
    { value: "off", label: "Off" },
    { value: "under", label: "Under" },
    { value: "instead", label: "Instead" },
  ] as const;

  let open = $state(false);
  let root: HTMLElement | undefined = $state();

  function onwindowclick(e: MouseEvent) {
    if (open && root && !root.contains(e.target as Node)) open = false;
  }

  function onkeydown(e: KeyboardEvent) {
    if (open && e.key === "Escape") {
      e.preventDefault();
      open = false;
    }
  }

  function wrong() {
    open = false;
    lyricsStore.picking = true;
  }

  function share() {
    open = false;
    lyricsStore.sharing = true;
  }

  const wordy = $derived(!!lyricsStore.lyrics && (lyricsStore.lyrics.synced.length > 0 || !!lyricsStore.lyrics.plain));

  function float() {
    open = false;
    void changeDesktopLyrics({ on: true }).catch(() => {});
  }

  function colours() {
    open = false;
    settingsDialog.reveal("appearance", "Lyric colours");
  }
</script>

<svelte:window onclick={onwindowclick} onkeydowncapture={onkeydown} />

<div class="options" class:stage bind:this={root}>
  <button
    class="icon-button trigger"
    class:on={open || lyricsStore.offset !== 0}
    aria-haspopup="dialog"
    aria-expanded={open}
    title={t("Lyrics options")}
    aria-label={t("Lyrics options")}
    onclick={() => (open = !open)}><Icon name="sliders" size={18} /></button
  >
  {#if open}
    <div class="menu sheet" class:up role="dialog" aria-label={t("Lyrics options")}>
      <div class="menu-label">{t("Timing for this song")}</div>
      <div class="timing">
        <button
          class="step"
          disabled={!lyricsStore.timed}
          title={t("Earlier (Alt + [)")}
          onclick={() => lyricsStore.nudge(-NUDGE_MS)}>−</button
        >
        <span class="offset" aria-live="polite">{describe(lyricsStore.offset)}</span>
        <button
          class="step"
          disabled={!lyricsStore.timed}
          title={t("Later (Alt + ])")}
          onclick={() => lyricsStore.nudge(NUDGE_MS)}>+</button
        >
      </div>
      <button class="row" disabled={!lyricsStore.timed} onclick={() => lyricsStore.tap()}>
        <Icon name="check" size={16} />
        <span class="text">
          <span>{t("Tap when a line starts")}</span>
          <span class="hint">{t("Press it, or Alt + \\, as you hear a line begin")}</span>
        </span>
      </button>
      {#if lyricsStore.offset !== 0}
        <button class="row" onclick={() => lyricsStore.setOffset(0)}>
          <Icon name="refresh" size={16} /><span class="text">{t("Undo the timing change")}</span>
        </button>
      {/if}
      <hr />
      <button class="row" onclick={wrong}>
        <Icon name="search" size={16} /><span class="text">{t("Wrong lyrics? Pick others")}</span>
      </button>
      <button class="row" disabled={!lyricsStore.timed} onclick={float}>
        <Icon name="mini" size={16} /><span class="text">{t("Show lyrics on the desktop")}</span>
      </button>
      <button class="row" disabled={!wordy} onclick={share}>
        <Icon name="download" size={16} /><span class="text">{t("Share lyrics as a picture")}</span>
      </button>
      <hr />
      {#if lyricsStore.latinable}
        <div class="menu-label">{t("Latin letters")}</div>
        <div class="tab-strip align" role="radiogroup" aria-label={t("Latin letters")}>
          {#each latins as l (l.value)}
            <button role="radio" aria-checked={look.latin === l.value} onclick={() => onlook({ ...look, latin: l.value })}
              >{t(l.label)}</button
            >
          {/each}
        </div>
        <hr />
      {/if}
      <div class="menu-label">{t("Text size")}</div>
      <div class="size">
        <input
          type="range"
          min="70"
          max="160"
          step="5"
          value={look.size}
          aria-label={t("Text size")}
          oninput={(e) => onlook({ ...look, size: Number((e.currentTarget as HTMLInputElement).value) })}
        />
        <span class="percent">{look.size}%</span>
      </div>
      <div class="tab-strip align" role="radiogroup" aria-label={t("Alignment")}>
        <button role="radio" aria-checked={look.align === "left"} onclick={() => onlook({ ...look, align: "left" })}
          >{t("Left")}</button
        >
        <button role="radio" aria-checked={look.align === "center"} onclick={() => onlook({ ...look, align: "center" })}
          >{t("Centre")}</button
        >
      </div>
      <button class="row colours" onclick={colours}>
        <Icon name="palette" size={16} /><span class="text">{t("Lyric colours")}</span>
      </button>
      <p class="hint foot">{t("Ctrl + mouse wheel over the lyrics changes the size too.")}</p>
    </div>
  {/if}
</div>

<style>
  .options {
    position: relative;
  }

  .trigger.on {
    color: var(--accent);
  }

  /* On the song view: a round chip like its other buttons. */
  .stage .trigger {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    padding: 0;
    border: none;
    border-radius: var(--radius-round);
    background: var(--stage-chip);
    color: var(--stage-fg);
  }

  .stage .trigger:hover {
    background: var(--stage-chip-hover);
  }

  .stage .trigger.on {
    color: var(--stage-fg-strong);
  }

  .sheet {
    top: calc(100% + var(--space-2));
    right: 0;
    width: 290px;
    padding: var(--space-2);
    color: var(--text-primary);
    font-size: var(--text-sm);
    font-weight: var(--weight-regular);
    text-align: left;
    animation: pop var(--duration-normal) var(--ease-emphasized);
  }

  /* Solid on the song view: a blur inside its blur is not drawn, and the lyrics showed through. */
  .stage .sheet {
    background: var(--surface-solid);
    backdrop-filter: none;
  }

  .sheet.up {
    top: auto;
    bottom: calc(100% + var(--space-2));
  }

  .timing {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-1) var(--space-2) var(--space-2);
  }

  .menu .step {
    flex: none;
    justify-content: center;
    width: 36px;
    height: 32px;
    padding: 0;
    border-radius: var(--radius-pill);
    background: var(--surface-2);
    font-size: var(--text-lg);
    font-weight: var(--weight-bold);
  }

  .offset {
    flex: 1;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }

  .menu .row {
    align-items: flex-start;
  }

  .menu button:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .hint {
    color: var(--text-muted);
    font-size: var(--text-xs);
  }

  .size {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-1) var(--space-3);
  }

  .size input {
    flex: 1;
  }

  .percent {
    width: 3.5em;
    text-align: right;
    font-variant-numeric: tabular-nums;
    color: var(--text-secondary);
  }

  .align {
    margin: var(--space-2) var(--space-3) 0;
  }

  .menu .align button {
    justify-content: center;
    width: auto;
    padding: var(--space-1) var(--space-3);
  }

  .menu .colours {
    margin-top: var(--space-2);
  }

  .foot {
    margin: var(--space-2) var(--space-3) var(--space-1);
  }

  @keyframes pop {
    from {
      opacity: 0;
      transform: scale(0.97);
    }
  }

  :global(:root[data-motion="off"]) .sheet {
    animation: none;
  }
</style>
