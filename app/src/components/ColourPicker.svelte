<script lang="ts">
  // Melo's colour picker. A hue ring around a square of lightness (up) and colourfulness
  // (across), in OKLCH, so equal steps look equal. Across runs from grey to the most colour a
  // screen can show at that lightness and hue, so the whole square is usable. The part of the square that would be too faint
  // on this theme's page is hatched, and the readout says how the colour reads. Swatches,
  // an eyedropper and a hex field sit underneath.

  import { onMount, untrack } from "svelte";
  import Icon from "./Icon.svelte";
  import { eyedropperEnded, eyedropperStarted } from "../lib/eyedropper";
  import { t } from "../lib/i18n.svelte";
  import {
    accentFrom,
    contrast,
    displayable,
    oklchToHex,
    oklchToRgb,
    parseCssColour,
    parseHex,
    rgbToOklch,
    type Oklch,
    type Rgb,
  } from "../lib/colour";

  interface Swatches {
    label: string;
    colours: string[];
  }

  let {
    value,
    against,
    swatches = [],
    use,
    notes,
    onchange,
    oncommit,
  }: {
    /** `#rrggbb`. */
    value: string;
    /** The page colour the colour will sit on. */
    against: Rgb;
    swatches?: Swatches[];
    /** The colour Melo will really use for one picked. Left out, the accent made from it. */
    use?: (rgb: Rgb) => string;
    /** Words for what the colour is for: too close to `against`, and moved to be readable. */
    notes?: { poor: string; adjusted: string };
    /** Every change, as it happens (for a live preview). */
    onchange: (hex: string) => void;
    /** A change that is finished: a drag let go, a swatch, a typed colour. */
    oncommit?: (hex: string) => void;
  } = $props();

  /** The most chroma a screen can show at this lightness and hue. */
  function maxChroma(L: number, H: number): number {
    let lo = 0;
    let hi = 0.4;
    for (let i = 0; i < 14; i++) {
      const mid = (lo + hi) / 2;
      if (displayable([L, mid, H])) lo = mid;
      else hi = mid;
    }
    return lo;
  }
  /** How far across the square a colour sits, 0 (grey) to 1 (as colourful as it gets). */
  const across = (c: Oklch) => {
    const max = maxChroma(c[0], c[2]);
    return max < 1e-4 ? 0 : Math.min(1, c[1] / max);
  };
  const RING = 232;
  const BAND = 18;
  // The square fits inside the ring, with a little air.
  const SIDE = Math.floor(((RING / 2 - BAND - 6) * 2) / Math.SQRT2);

  // L, C and H are kept here, so the hue stays put while chroma is at nought.
  let colour = $state<Oklch>(fromHex(untrack(() => value)));
  let sent = untrack(() => value);
  $effect(() => {
    // Follows a value changed from outside (a swatch, Reset), not one this picker sent.
    if (value !== sent) {
      colour = fromHex(value);
      sent = value;
    }
  });

  const hex = $derived(oklchToHex(colour));
  let typed = $state("");
  let typing = $state(false);

  function fromHex(h: string): Oklch {
    const rgb = parseHex(h);
    return rgb ? rgbToOklch(rgb) : [0.7, 0.15, 250];
  }

  function emit(next: Oklch, commit = false) {
    colour = next;
    const h = oklchToHex(next);
    sent = h;
    onchange(h);
    if (commit) oncommit?.(h);
  }

  // How it reads. An accent marks controls, so 3:1 is the floor; 4.5:1 reads as text too.
  const ratio = $derived(contrast(oklchToRgb(colour), against));
  const reads = $derived(ratio >= 4.5 ? "text" : ratio >= 3 ? "large" : "poor");
  const used = $derived(use ? use(oklchToRgb(colour)) : accentFrom(oklchToRgb(colour), against).accent);
  // Said only when it matters: the pick is too faint, or Melo moves it far.
  const nudged = $derived(reads === "poor" || distance(used, hex) > 0.08);
  const lighter = $derived(fromHex(used)[0] > colour[0]);

  function distance(a: string, b: string) {
    const [x, y] = [fromHex(a), fromHex(b)];
    return Math.abs(x[0] - y[0]) + Math.abs(x[1] - y[1]);
  }

  // Drawing

  let ring: HTMLCanvasElement;
  let plane: HTMLCanvasElement;
  let frame = 0;

  onMount(() => {
    drawRing();
    return () => cancelAnimationFrame(frame);
  });

  $effect(() => {
    // Redrawn when the hue or the page changes, once a frame at most.
    const h = colour[2];
    const bg = against;
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => drawPlane(h, bg));
  });

  function drawRing() {
    const dpr = window.devicePixelRatio || 1;
    ring.width = ring.height = Math.round(RING * dpr);
    const g = ring.getContext("2d");
    if (!g) return;
    g.scale(dpr, dpr);
    const r = RING / 2;
    for (let deg = 0; deg < 360; deg += 1) {
      const [cr, cg, cb] = oklchToRgb([0.74, 0.14, deg]);
      g.beginPath();
      // The ring's 0° is at the top, going round clockwise.
      const a0 = ((deg - 90.6) * Math.PI) / 180;
      const a1 = ((deg - 89.2) * Math.PI) / 180;
      g.arc(r, r, r - 1, a0, a1);
      g.arc(r, r, r - BAND, a1, a0, true);
      g.closePath();
      g.fillStyle = `rgb(${cr},${cg},${cb})`;
      g.fill();
    }
  }

  function drawPlane(h: number, bg: Rgb) {
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const n = Math.round(SIDE * dpr);
    if (plane.width !== n) plane.width = plane.height = n;
    const g = plane.getContext("2d");
    if (!g) return;
    const img = g.createImageData(n, n);
    const d = img.data;
    const stripe = Math.max(2, Math.round(3 * dpr));
    for (let y = 0; y < n; y++) {
      const L = 1 - y / (n - 1);
      const max = maxChroma(L, h);
      for (let x = 0; x < n; x++) {
        const c: Oklch = [L, (x / (n - 1)) * max, h];
        const i = (y * n + x) * 4;
        let rgb = oklchToRgb(c);
        if (contrast(rgb, bg) < 3 && (x + y) % (stripe * 3) < stripe) {
          // Too faint on this page: hatched with the page colour.
          rgb = [(rgb[0] + bg[0]) / 2, (rgb[1] + bg[1]) / 2, (rgb[2] + bg[2]) / 2];
        }
        d[i] = rgb[0];
        d[i + 1] = rgb[1];
        d[i + 2] = rgb[2];
        d[i + 3] = 255;
      }
    }
    g.putImageData(img, 0, 0);
  }

  // Pointer

  function fromRing(e: PointerEvent, commit = false) {
    const box = ring.getBoundingClientRect();
    const x = e.clientX - box.left - box.width / 2;
    const y = e.clientY - box.top - box.height / 2;
    const deg = ((Math.atan2(y, x) * 180) / Math.PI + 90 + 360) % 360;
    // Keeps the place in the square: as colourful, relatively, in the new hue.
    const f = across(colour);
    emit([colour[0], f * maxChroma(colour[0], deg), deg], commit);
  }

  function fromPlane(e: PointerEvent, commit = false) {
    const box = plane.getBoundingClientRect();
    const fx = Math.min(1, Math.max(0, (e.clientX - box.left) / box.width));
    const fy = Math.min(1, Math.max(0, (e.clientY - box.top) / box.height));
    emit(at(1 - fy, fx), commit);
  }

  /** The colour at lightness `L` and `f` of the way across, in the current hue. */
  function at(L: number, f: number): Oklch {
    return [L, f * maxChroma(L, colour[2]), colour[2]];
  }

  function drag(node: HTMLElement, pick: (e: PointerEvent, commit?: boolean) => void) {
    const down = (e: PointerEvent) => {
      if (e.button !== 0) return;
      node.setPointerCapture(e.pointerId);
      node.focus();
      pick(e);
      const move = (m: PointerEvent) => pick(m);
      const up = (u: PointerEvent) => {
        pick(u, true);
        node.removeEventListener("pointermove", move);
        node.removeEventListener("pointerup", up);
        node.removeEventListener("pointercancel", up);
      };
      node.addEventListener("pointermove", move);
      node.addEventListener("pointerup", up);
      node.addEventListener("pointercancel", up);
    };
    node.addEventListener("pointerdown", down);
    return { destroy: () => node.removeEventListener("pointerdown", down) };
  }

  // Keyboard: arrows move, Shift moves ten times as far.

  function ringKey(e: KeyboardEvent) {
    const step = e.shiftKey ? 10 : 1;
    const by = { ArrowRight: step, ArrowUp: step, ArrowLeft: -step, ArrowDown: -step }[e.key];
    if (by === undefined) return;
    e.preventDefault();
    const deg = (colour[2] + by + 360) % 360;
    emit([colour[0], across(colour) * maxChroma(colour[0], deg), deg], true);
  }

  function planeKey(e: KeyboardEvent) {
    const step = e.shiftKey ? 0.1 : 0.01;
    let L = colour[0];
    let f = across(colour);
    if (e.key === "ArrowUp") L += step;
    else if (e.key === "ArrowDown") L -= step;
    else if (e.key === "ArrowRight") f += step;
    else if (e.key === "ArrowLeft") f -= step;
    else return;
    e.preventDefault();
    emit(at(Math.min(1, Math.max(0, L)), Math.min(1, Math.max(0, f))), true);
  }

  // Thumbs

  const ringThumb = $derived.by(() => {
    const a = ((colour[2] - 90) * Math.PI) / 180;
    const r = RING / 2 - BAND / 2 - 0.5;
    return { x: RING / 2 + r * Math.cos(a), y: RING / 2 + r * Math.sin(a) };
  });
  const planeThumb = $derived({ x: across(colour) * SIDE, y: (1 - colour[0]) * SIDE });

  // Hex, copy and the eyedropper

  function typedHex(): string | null {
    const raw = typed.trim().replace(/^#?/, "#");
    const full = /^#[0-9a-f]{3}$/i.test(raw) ? "#" + [...raw.slice(1)].map((c) => c + c).join("") : raw;
    return parseHex(full) ? full.toLowerCase() : null;
  }

  function useTyped() {
    typing = false;
    const h = typedHex();
    // Leaving the field without a change picks nothing.
    if (h && h !== hex) emit(fromHex(h), true);
  }

  let copied = $state(false);
  async function copy() {
    try {
      await navigator.clipboard.writeText(hex);
      copied = true;
      setTimeout(() => (copied = false), 1400);
    } catch {
      // No clipboard access: the hex is still there to select.
    }
  }

  interface EyeDropperResult {
    sRGBHex: string;
  }
  type EyeDropperCtor = new () => { open(): Promise<EyeDropperResult> };
  const Dropper = (globalThis as unknown as { EyeDropper?: EyeDropperCtor }).EyeDropper;
  async function pickFromScreen() {
    if (!Dropper) return;
    eyedropperStarted();
    try {
      const { sRGBHex } = await new Dropper().open();
      // Some engines give rgb() instead of hex.
      const rgb = parseCssColour(sRGBHex);
      if (rgb) emit(rgbToOklch(rgb), true);
    } catch {
      // Escape closes the eyedropper without a colour.
    } finally {
      eyedropperEnded();
    }
  }

  function pickSwatch(h: string) {
    emit(fromHex(h), true);
  }
</script>

<div class="picker">
  <div class="wheel" style:--ring="{RING}px" style:--side="{SIDE}px">
    <canvas
      bind:this={ring}
      class="ring"
      tabindex="0"
      role="slider"
      aria-label={t("Hue")}
      aria-valuemin={0}
      aria-valuemax={359}
      aria-valuenow={Math.round(colour[2])}
      aria-valuetext={t("{degrees} degrees", { degrees: Math.round(colour[2]) })}
      onkeydown={ringKey}
      use:drag={fromRing}
    ></canvas>
    <span class="thumb ring-thumb" style:left="{ringThumb.x}px" style:top="{ringThumb.y}px" aria-hidden="true"></span>
    <div class="square">
      <canvas
        bind:this={plane}
        tabindex="0"
        role="slider"
        aria-label={t("Lightness and colourfulness")}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(colour[0] * 100)}
        aria-valuetext={t("Lightness {l}%, colourfulness {c}%", {
          l: Math.round(colour[0] * 100),
          c: Math.round(across(colour) * 100),
        })}
        onkeydown={planeKey}
        use:drag={fromPlane}
      ></canvas>
      <span
        class="thumb"
        style:left="{planeThumb.x}px"
        style:top="{planeThumb.y}px"
        style:background={hex}
        aria-hidden="true"
      ></span>
    </div>
  </div>

  <div class="side">
    <div class="now">
      <span class="chip" style:background={hex} aria-hidden="true"></span>
      <input
        class="hex"
        aria-label={t("Colour as hex")}
        spellcheck="false"
        maxlength="7"
        value={typing ? typed : hex}
        onfocus={() => {
          typed = hex;
          typing = true;
        }}
        oninput={(e) => (typed = e.currentTarget.value)}
        onblur={useTyped}
        onkeydown={(e) => {
          if (e.key === "Enter") e.currentTarget.blur();
          if (e.key === "Escape") {
            typing = false;
            e.currentTarget.blur();
          }
        }}
      />
      <button class="icon" title={copied ? t("Copied") : t("Copy")} aria-label={t("Copy")} onclick={copy}>
        <Icon name={copied ? "check" : "copy"} size={18} />
      </button>
      {#if Dropper}
        <button class="icon" title={t("Pick a colour from the screen")} aria-label={t("Pick a colour from the screen")} onclick={pickFromScreen}>
          <Icon name="eyedropper" size={18} />
        </button>
      {/if}
    </div>

    <p class="reads {reads}" aria-live="polite">
      <span class="dot" aria-hidden="true"></span>
      {reads === "text" ? t("Readable") : reads === "large" ? t("Large text only") : (notes?.poor ?? t("Too faint on this page"))}
      <span class="ratio">{ratio.toFixed(1)}:1</span>
    </p>
    {#if nudged}
      <p class="nudge">
        <span class="chip small" style:background={used} aria-hidden="true"></span>
        <span>
          {notes
            ? notes.adjusted
            : reads !== "poor"
            ? t("Melo adjusts it a little, so it works as an accent on this theme")
            : lighter
              ? t("Too dark to see here, so Melo uses this lighter shade")
              : t("Too light to see here, so Melo uses this darker shade")}
        </span>
      </p>
    {/if}

    {#each swatches.filter((s) => s.colours.length) as set (set.label)}
      <div class="swatches">
        <span class="label">{set.label}</span>
        <div class="row">
          {#each set.colours as c (c)}
            <button
              class="swatch"
              class:on={c.toLowerCase() === hex.toLowerCase()}
              style:background={c}
              aria-label={c}
              title={c}
              onclick={() => pickSwatch(c)}
            ></button>
          {/each}
        </div>
      </div>
    {/each}
  </div>
</div>

<style>
  .picker {
    display: flex;
    gap: var(--space-5);
    align-items: flex-start;
    flex-wrap: wrap;
  }

  .wheel {
    position: relative;
    width: var(--ring);
    height: var(--ring);
    flex: none;
  }

  .ring {
    width: 100%;
    height: 100%;
    border-radius: 50%;
    cursor: crosshair;
    touch-action: none;
    /* Only the band takes the pointer; the square inside has its own. */
    mask-image: radial-gradient(circle, transparent 56%, #000 57%);
  }

  .square {
    position: absolute;
    left: calc((var(--ring) - var(--side)) / 2);
    top: calc((var(--ring) - var(--side)) / 2);
    width: var(--side);
    height: var(--side);
  }

  .square canvas {
    width: 100%;
    height: 100%;
    display: block;
    border-radius: var(--radius-sm);
    cursor: crosshair;
    touch-action: none;
  }

  canvas:focus-visible {
    outline: calc(var(--border-width) * 2) solid var(--focus-ring);
    outline-offset: var(--space-1);
  }

  .thumb {
    position: absolute;
    width: var(--space-4);
    height: var(--space-4);
    translate: -50% -50%;
    border-radius: 50%;
    /* Light rim and dark halo, so it shows on any colour. */
    border: calc(var(--border-width) * 2) solid white;
    box-shadow: var(--shadow-1);
    pointer-events: none;
  }

  .ring-thumb {
    background: transparent;
  }

  .side {
    display: grid;
    gap: var(--space-3);
    min-width: 0;
    flex: 1 1 14rem;
  }

  .now {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .chip {
    width: var(--space-6);
    height: var(--space-6);
    border-radius: var(--radius-sm);
    flex: none;
    border: var(--border-width) solid var(--border);
  }

  .chip.small {
    width: var(--space-4);
    height: var(--space-4);
    margin-top: var(--space-1);
  }

  .hex {
    width: 7.5em;
    font-family: var(--font-mono);
    text-transform: lowercase;
  }

  .icon {
    display: grid;
    place-items: center;
    width: var(--space-6);
    height: var(--space-6);
    padding: 0;
    border: none;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
  }

  .icon:hover {
    color: var(--text-primary);
    background: var(--surface-3);
  }

  .reads {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    margin: 0;
    font-size: var(--text-sm);
  }

  .reads .dot {
    width: var(--space-2);
    height: var(--space-2);
    border-radius: 50%;
    background: var(--success);
  }

  .reads.large .dot {
    background: var(--warning);
  }

  .reads.poor .dot {
    background: var(--danger);
  }

  .ratio {
    color: var(--text-muted);
    font-family: var(--font-mono);
  }

  .nudge {
    display: flex;
    gap: var(--space-2);
    margin: 0;
    font-size: var(--text-sm);
    color: var(--text-muted);
  }

  .swatches {
    display: grid;
    gap: var(--space-1);
  }

  .label {
    font-size: var(--text-xs);
    color: var(--text-muted);
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .swatch {
    width: var(--space-5);
    height: var(--space-5);
    border-radius: 50%;
    border: var(--border-width) solid var(--border);
    padding: 0;
  }

  .swatch.on {
    outline: calc(var(--border-width) * 2) solid var(--text-primary);
    outline-offset: var(--space-1);
  }
</style>
