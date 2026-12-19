<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { decibels, eqBands, eqLimit, eqPresets, presetPreamp } from "../lib/sound";
  import type { Settings } from "../lib/types";

  /**
   * The equalizer's bands and preamp. Moving a slider is heard at once through `onpreview`;
   * letting go saves through `onchange`.
   */
  let {
    settings,
    onpreview,
    onchange,
  }: {
    settings: Settings;
    onpreview: (next: Settings) => void;
    onchange: (next: Settings) => void;
  } = $props();

  function withBand(i: number, value: number): Settings {
    const bands = [...settings.eq_bands];
    bands[i] = value;
    const preset = eqPresets.find((p) => p.bands.every((b, j) => b === bands[j]));
    return { ...settings, eq_bands: bands, eq_preset: preset?.id ?? "custom" };
  }

  function pick(id: string) {
    const preset = eqPresets.find((p) => p.id === id);
    if (preset)
      onchange({
        ...settings,
        eq_preset: id,
        eq_bands: [...preset.bands],
        eq_preamp: presetPreamp(preset.bands),
      });
  }
</script>

<div class="card-row">
  <span id="eq-preset-label">{t("Preset")}</span>
  <select
    aria-labelledby="eq-preset-label"
    value={settings.eq_preset}
    onchange={(e) => pick(e.currentTarget.value)}
  >
    {#each eqPresets as p (p.id)}
      <option value={p.id}>{t(p.label)}</option>
    {/each}
    {#if settings.eq_preset === "custom"}<option value="custom">{t("Custom")}</option>{/if}
  </select>
</div>
<div class="card-row bands">
  <label class="band preamp">
    <span class="db">{decibels(settings.eq_preamp)}</span>
    <input
      type="range"
      min={-eqLimit}
      max={eqLimit}
      step="5"
      value={settings.eq_preamp}
      aria-label={t("Preamp")}
      aria-valuetext={decibels(settings.eq_preamp)}
      oninput={(e) => onpreview({ ...settings, eq_preamp: Number(e.currentTarget.value) })}
      onchange={(e) => onchange({ ...settings, eq_preamp: Number(e.currentTarget.value) })}
      ondblclick={() => onchange({ ...settings, eq_preamp: 0 })}
    />
    <span class="hz">{t("Preamp")}</span>
  </label>
  <span class="divider" aria-hidden="true"></span>
  {#each eqBands as hz, i (hz)}
    {@const value = settings.eq_bands[i] ?? 0}
    <label class="band">
      <span class="db">{decibels(value)}</span>
      <input
        type="range"
        min={-eqLimit}
        max={eqLimit}
        step="5"
        {value}
        aria-label={`${hz}Hz`}
        aria-valuetext={decibels(value)}
        oninput={(e) => onpreview(withBand(i, Number(e.currentTarget.value)))}
        onchange={(e) => onchange(withBand(i, Number(e.currentTarget.value)))}
        ondblclick={() => onchange(withBand(i, 0))}
      />
      <span class="hz">{hz}</span>
    </label>
  {/each}
</div>

<style>
  .bands {
    justify-content: space-between;
    align-items: stretch;
    gap: var(--space-1);
    padding-top: var(--space-4);
    padding-bottom: var(--space-4);
  }

  .band {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
  }

  .band input {
    writing-mode: vertical-lr;
    direction: rtl;
    width: 24px;
    height: 140px;
    margin: 0;
    accent-color: var(--accent);
    cursor: pointer;
  }

  .db,
  .hz {
    color: var(--text-muted);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .hz {
    color: var(--text-secondary);
    font-weight: var(--weight-medium);
  }

  .divider {
    width: 1px;
    align-self: stretch;
    margin: 0 var(--space-2);
    background: var(--border);
  }
</style>
