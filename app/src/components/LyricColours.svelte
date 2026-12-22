<script lang="ts">
  // The colours lyrics are drawn in: a small song view that shows them, four colours to pick,
  // and Melo's colour picker for the one being changed. Changes show in the sample as they
  // are dragged, and are saved when let go.
  import ColourPicker from "./ColourPicker.svelte";
  import { MELO_SWATCHES, remember } from "../lib/accent";
  import { contrast, toHex, type Rgb } from "../lib/colour";
  import { t } from "../lib/i18n.svelte";
  import { LARGE, over, readableGround, readableOn, TEXT } from "../lib/lyric-colours";
  import { stageColours } from "../lib/lyric-vars.svelte";
  import { trackColour } from "../lib/palette";
  import { playerStore } from "../lib/player.svelte";
  import type { LyricsColours, Settings } from "../lib/types";

  let {
    settings,
    coverColours,
    onchange,
  }: {
    settings: Settings;
    coverColours: string[];
    onchange: (settings: Settings) => void;
  } = $props();

  type Part = keyof LyricsColours;
  const parts: { id: Part; label: string }[] = [
    { id: "sung", label: "Being sung" },
    { id: "upcoming", label: "Still to come" },
    { id: "past", label: "Already sung" },
    { id: "background", label: "Background" },
  ];

  let editing = $state<Part | null>(null);
  /** The colour under the pointer, before it is let go. */
  let trying = $state<string | null>(null);
  const picks = $derived(
    editing && trying ? { ...settings.lyrics_colours, [editing]: trying } : settings.lyrics_colours,
  );
  // The same colour of the cover the song view takes.
  const art = $derived(playerStore.state.track?.art ?? null);
  const artWeb = $derived(playerStore.state.track?.art_url ?? null);
  let cover = $state<string | null>(null);
  $effect(() => {
    cover = null;
    if (!art && !artWeb) return;
    let stale = false;
    void trackColour({ art, art_url: artWeb })
      .then((hex) => !stale && (cover = hex))
      .catch(() => {});
    return () => (stale = true);
  });
  const view = $derived(stageColours(cover, coverColours, settings.backdrop, picks));
  /** The part of the song view where words are hardest to read, for the picker's readout. */
  const hardest = $derived(
    view.grounds.reduce((a, b) => (contrast(view.fg, b) < contrast(view.fg, a) ? b : a)),
  );
  // What a part is when nothing is picked for it.
  const auto = $derived(stageColours(cover, coverColours, settings.backdrop, { ...picks, sung: "" }).auto);

  function shown(part: Part): string {
    return picks[part] || (part === "background" ? toHex(view.ground) : auto[part]);
  }

  /** The colour as it will be drawn, moved until it reads. */
  function used(part: Part, rgb: Rgb): string {
    if (part === "background") return toHex(readableGround(rgb, view.fg));
    return toHex(readableOn(rgb, view.grounds, part === "past" ? LARGE : TEXT));
  }

  function open(part: Part) {
    trying = null;
    editing = editing === part ? null : part;
  }

  function save(part: Part, hex: string) {
    trying = null;
    const recent = hex ? remember(settings.recent_colours, hex) : settings.recent_colours;
    onchange({ ...settings, lyrics_colours: { ...settings.lyrics_colours, [part]: hex }, recent_colours: recent });
  }

  const any = $derived(Object.values(settings.lyrics_colours).some(Boolean));
  function reset() {
    trying = null;
    editing = null;
    onchange({ ...settings, lyrics_colours: { sung: "", upcoming: "", past: "", background: "" } });
  }

  const sample = $derived([t("The night is"), " ", t("getting brighter")]);
  const notes = $derived(
    editing === "background"
      ? { poor: t("Too close to the words"), adjusted: t("Melo uses this shade, so the words stay clear") }
      : { poor: t("Too faint here"), adjusted: t("Melo uses this shade, so it stays readable") },
  );
</script>

<div class="sample" style={view.vars} style:--cover={cover} aria-hidden="true">
  <span class="past">{t("We drove until the morning")}</span>
  <span class="now"
    ><span class="ly-word" style:--ly-p="1">{sample[0]}{sample[1]}</span><span class="ly-word" style:--ly-p="0.45"
      >{sample[2]}</span
    ></span
  >
  <span class="soon">{t("and every window glows")}</span>
</div>

<div class="parts">
  {#each parts as part (part.id)}
    <button class="part" class:selected={editing === part.id} aria-expanded={editing === part.id} onclick={() => open(part.id)}>
      <span class="chip" style:background={shown(part.id)}></span>
      <span class="name">
        {t(part.label)}
        <small>{settings.lyrics_colours[part.id] ? t("Your colour") : t("Automatic")}</small>
      </span>
    </button>
  {/each}
</div>

{#if editing}
  {@const part = editing}
  {#key part}
    <ColourPicker
      value={settings.lyrics_colours[part] || (part === "background" ? auto.background : auto[part])}
      against={part === "background" ? over(view.fg, 0.55, view.ground) : hardest}
      swatches={[
        { label: t("From this cover"), colours: coverColours },
        { label: t("Melo"), colours: MELO_SWATCHES },
        { label: t("Recent"), colours: settings.recent_colours },
      ]}
      use={(rgb) => used(part, rgb)}
      {notes}
      onchange={(hex) => (trying = hex)}
      oncommit={(hex) => save(part, hex)}
    />
  {/key}
{/if}
{#if any}
  <div class="actions">
    {#if editing && settings.lyrics_colours[editing]}
      {@const part = editing}
      <button class="secondary" onclick={() => save(part, "")}>{t("Automatic again")}</button>
    {/if}
    <button class="text-button" onclick={reset}>{t("Reset all lyric colours")}</button>
  </div>
{/if}

<style>
  .sample {
    --lyrics-rest: var(--lyrics-unsung);
    display: grid;
    gap: var(--space-2);
    padding: var(--space-4) var(--space-5);
    border-radius: var(--radius-md);
    /* Drawn as the song view is, over the page it would cover. */
    background:
      linear-gradient(
        color-mix(in srgb, var(--cover, transparent) calc(var(--stage-tint-mix) / 2), transparent),
        transparent
      ),
      linear-gradient(var(--stage-bg), var(--stage-bg)), var(--glass-base, var(--bg));
    font-size: var(--text-xl);
    font-weight: var(--weight-bold);
    line-height: var(--leading-tight);
  }

  .past {
    color: var(--ly-past, var(--stage-line-idle));
  }

  .soon {
    color: var(--ly-soon, var(--stage-line-soon));
  }

  .parts {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(130px, 1fr));
    gap: var(--space-2);
  }

  .part {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
    border: var(--border-width) solid var(--border);
    border-radius: var(--radius-md);
    background: transparent;
    color: var(--text-primary);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .part:hover {
    background: var(--surface-2);
  }

  .part.selected {
    border-color: var(--accent);
  }

  .chip {
    flex: none;
    width: 24px;
    height: 24px;
    border: var(--border-width) solid var(--border);
    border-radius: var(--radius-round);
  }

  .name {
    display: grid;
  }

  .name small {
    color: var(--text-muted);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-3);
  }
</style>
