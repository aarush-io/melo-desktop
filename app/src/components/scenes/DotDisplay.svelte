<script lang="ts">
  // The cover drawn as a grid of dots: bigger and brighter where the picture is light. A
  // column of light sweeps across as the song goes. It only draws when something changes.
  import { artUrl } from "../../lib/api";
  import type { Clock } from "../../lib/clock";
  import { dotRadius, progressOf } from "../../lib/scene";
  import { startLoop, prefersReducedMotion } from "../../lib/loop";
  import { t } from "../../lib/i18n.svelte";
  import type { Track } from "../../lib/types";

  let { track, playing, clock }: { track: Track; playing: boolean; clock: Clock } = $props();

  const COLS = 44;
  let canvas: HTMLCanvasElement;
  let bright: number[] | null = null;
  let sweepCol = -1;
  const reduced = prefersReducedMotion();

  const css = (el: Element, name: string) => getComputedStyle(el).getPropertyValue(name).trim();

  function paint() {
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const w = canvas.clientWidth;
    const dpr = Math.min(2, devicePixelRatio || 1);
    if (canvas.width !== Math.round(w * dpr)) {
      canvas.width = canvas.height = Math.round(w * dpr);
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, w);
    const on = css(canvas, "--scene-dot-on") || "#fff";
    const off = css(canvas, "--scene-dot-off") || "#333";
    const cell = w / COLS;
    for (let y = 0; y < COLS; y++) {
      for (let x = 0; x < COLS; x++) {
        const b = bright?.[y * COLS + x] ?? 0.15;
        const lit = x === sweepCol;
        const r = Math.max(cell * 0.08, dotRadius(lit ? Math.min(1, b + 0.45) : b, cell));
        ctx.fillStyle = b > 0.04 || lit ? on : off;
        ctx.globalAlpha = lit ? 1 : 0.3 + 0.7 * b;
        ctx.beginPath();
        ctx.arc(x * cell + cell / 2, y * cell + cell / 2, r, 0, Math.PI * 2);
        ctx.fill();
      }
    }
    ctx.globalAlpha = 1;
  }

  // Sample the cover down to one brightness per dot.
  $effect(() => {
    const src = artUrl(track.art) ?? track.art_url;
    bright = null;
    let stale = false;
    if (src) {
      const img = new Image();
      img.crossOrigin = "anonymous";
      img.onload = () => {
        if (stale) return;
        try {
          const c = document.createElement("canvas");
          c.width = c.height = COLS;
          const g = c.getContext("2d", { willReadFrequently: true })!;
          // A cover with see-through parts is read as mid-grey there, not black.
          g.fillStyle = "gray"; /* token-ok: sampling only, never shown */
          g.fillRect(0, 0, COLS, COLS);
          // Crop to the middle square, like the record label does.
          const s = Math.min(img.naturalWidth, img.naturalHeight);
          g.drawImage(img, (img.naturalWidth - s) / 2, (img.naturalHeight - s) / 2, s, s, 0, 0, COLS, COLS);
          const d = g.getImageData(0, 0, COLS, COLS).data;
          const out: number[] = [];
          for (let i = 0; i < d.length; i += 4) out.push((0.2126 * (d[i] ?? 0) + 0.7152 * (d[i + 1] ?? 0) + 0.0722 * (d[i + 2] ?? 0)) / 255);
          bright = out;
        } catch {
          bright = null; // a cover the browser will not let us read: a plain grid
        }
        paint();
      };
      img.src = src;
    }
    paint();
    return () => (stale = true);
  });

  $effect(() => {
    void track.id;
    const step = () => {
      const col = Math.min(COLS - 1, Math.floor(progressOf(clock.now(), track.duration_ms) * COLS));
      if (col !== sweepCol) {
        sweepCol = col;
        paint();
      }
    };
    if (reduced) {
      step();
      const tick = setInterval(step, 1000);
      return () => clearInterval(tick);
    }
    if (!playing) {
      step();
      return;
    }
    return startLoop(() => {
      step();
      return true;
    });
  });
</script>

<canvas bind:this={canvas} class="dots" aria-label={t("Dot display")}></canvas>

<style>
  .dots {
    display: block;
    width: 100%;
    aspect-ratio: 1;
    border-radius: var(--radius-card);
    background: var(--scene-platter);
  }
</style>
