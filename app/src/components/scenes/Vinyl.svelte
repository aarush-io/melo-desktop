<script lang="ts">
  // A turntable. The cover is the label; the record turns only while the song plays, and the
  // tonearm sits where the song is. Drag the arm to seek (the arm is also a seek slider for the
  // keyboard and screen readers).
  import { startLoop, prefersReducedMotion } from "../../lib/loop";
  import type { Clock } from "../../lib/clock";
  import { ARM_REST, ARM_EASE_MS, armTarget, bands, easeToward, progressFromArm, progressOf, settled, spinSpeed } from "../../lib/scene";
  import { t } from "../../lib/i18n.svelte";
  import Cover from "../Cover.svelte";
  import { songFallback } from "../../lib/cover-fallback";
  import type { Track } from "../../lib/types";

  let {
    track,
    playing,
    clock,
    albumMs = [],
    onseek,
  }: {
    track: Track;
    playing: boolean;
    clock: Clock;
    /** Lengths of the album's tracks when the queue is one album; draws a gap between them. */
    albumMs?: number[];
    onseek: (ms: number) => void;
  } = $props();

  let root: HTMLElement;
  let drag = $state<number | null>(null);
  let lifted = $state(false);
  const reduced = prefersReducedMotion();
  const gaps = $derived(bands(albumMs).slice(1));

  // The arm lifts while one song gives way to the next.
  let lastId = -1;
  // The first song just sets the id; only a change lifts the arm.
  $effect(() => {
    const id = track.id;
    const first = lastId === -1;
    const same = id === lastId;
    lastId = id;
    if (first || same) return;
    lifted = true;
    const timer = setTimeout(() => (lifted = false), 900);
    return () => clearTimeout(timer);
  });

  let angle = 0;
  let speed = 0;
  let arm = ARM_REST;

  function draw() {
    root.style.setProperty("--rot", `${angle}deg`);
    root.style.setProperty("--arm", `${arm}deg`);
  }

  $effect(() => {
    const on = playing && !lifted;
    void track.id;
    if (reduced) {
      arm = armTarget(progressOf(clock.now(), track.duration_ms), on);
      draw();
      // Reduced motion: no spin, but the arm still shows where the song is.
      const tick = setInterval(() => {
        arm = armTarget(progressOf(clock.now(), track.duration_ms), playing && !lifted);
        draw();
      }, 500);
      return () => clearInterval(tick);
    }
    return startLoop((dt) => {
      const target = drag != null ? drag : armTarget(progressOf(clock.now(), track.duration_ms), on);
      arm = easeToward(arm, target, dt, ARM_EASE_MS);
      speed = spinSpeed(speed, playing, dt);
      angle = (angle + speed * dt) % 360;
      draw();
      return drag != null || !settled(speed, arm, target, playing);
    });
  });

  // The arm pivots at 82% / 16% of the box; its needle points about 16.5° left of straight down.
  const NEEDLE_OFFSET = (Math.atan(16 / 54) * 180) / Math.PI;
  function angleAt(e: PointerEvent): number {
    const box = root.getBoundingClientRect();
    const dx = e.clientX - (box.left + box.width * 0.82);
    const dy = e.clientY - (box.top + box.height * 0.16);
    return (Math.atan2(-dx, dy) * 180) / Math.PI - NEEDLE_OFFSET;
  }
  function down(e: PointerEvent) {
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
    drag = angleAt(e);
  }
  function move(e: PointerEvent) {
    if (drag != null) drag = angleAt(e);
  }
  function up() {
    if (drag == null) return;
    onseek(Math.round(progressFromArm(drag) * track.duration_ms));
    drag = null;
  }
  function key(e: KeyboardEvent) {
    const step = e.key === "ArrowRight" || e.key === "ArrowUp" ? 5000 : e.key === "ArrowLeft" || e.key === "ArrowDown" ? -5000 : 0;
    if (!step) return;
    e.preventDefault();
    e.stopPropagation();
    onseek(Math.max(0, Math.min(track.duration_ms, clock.now() + step)));
  }
</script>

<div class="vinyl" class:playing bind:this={root} aria-label={t("Turntable")}>
  <div class="disc">
    {#each gaps as g (g.from)}
      <i class="gap" style:inset="{(1 - (0.92 - g.from * 0.5)) * 50}%"></i>
    {/each}
    <div class="label"><Cover art={track.art} url={track.art_url} fallback={songFallback(track)} size="fill" label={track.album ?? ""} /></div>
    <b class="spindle"></b>
  </div>
  <div class="sheen" aria-hidden="true"></div>
  <svg
    class="arm"
    viewBox="0 0 100 100"
    role="slider"
    tabindex="0"
    aria-label={t("Seek")}
    aria-valuemin="0"
    aria-valuemax="100"
    aria-valuenow={Math.round(progressOf(clock.now(), track.duration_ms) * 100)}
    onpointerdown={down}
    onpointermove={move}
    onpointerup={up}
    onpointercancel={up}
    onkeydown={key}
  >
    <path class="arm-shadow" d="M84 18 L71 65 L68 72" />
    <line class="arm-weight" x1="82" y1="16" x2="89" y2="5" />
    <circle class="arm-base" cx="82" cy="16" r="6.5" />
    <path class="arm-tube" d="M82 16 L69 63 L66 70" />
    <path class="arm-head" d="M63.2 67.6 L69.4 69.9 L67.4 76.2 L61.2 73.9 Z" />
    <circle class="arm-cap" cx="82" cy="16" r="2.6" />
    <path class="arm-hit" d="M82 16 L69 63 L66 70" />
  </svg>
</div>

<style>
  .vinyl {
    position: relative;
    width: 100%;
    aspect-ratio: 1;
    --rot: 0deg;
    --arm: -32deg;
  }
  .disc {
    position: absolute;
    inset: 4% 8% 4% 0;
    border-radius: 50%; /* a record and a reel are round in every style */
    background:
      repeating-radial-gradient(circle, transparent 0 2px, var(--scene-groove) 2px 3px),
      var(--scene-platter);
    transform: rotate(var(--rot));
    will-change: transform;
  }
  .gap {
    position: absolute;
    border-radius: 50%; /* a record and a reel are round in every style */
    border: var(--border-width) solid color-mix(in srgb, var(--stage-fg) 22%, transparent);
  }
  .label {
    position: absolute;
    inset: 31%;
    border-radius: 50%; /* a record and a reel are round in every style */
    overflow: hidden;
    border: calc(var(--border-width) * 3) solid var(--scene-label-ring);
    box-sizing: border-box;
  }
  .label :global(.cover) {
    width: 100%;
    height: 100%;
    border-radius: 50%; /* a record and a reel are round in every style */
  }
  .label :global(img) {
    width: 100%;
    height: 100%;
    object-fit: cover;
    border-radius: 50%; /* a record and a reel are round in every style */
  }
  .spindle {
    position: absolute;
    inset: 48.5%;
    border-radius: 50%; /* a record and a reel are round in every style */
    background: var(--scene-platter);
  }
  /* The light does not turn with the record: that is what sells the spin. */
  .sheen {
    position: absolute;
    inset: 4% 8% 4% 0;
    border-radius: 50%; /* a record and a reel are round in every style */
    pointer-events: none;
    background: conic-gradient(
      from 20deg,
      transparent 0 20%,
      color-mix(in srgb, var(--stage-fg) 12%, transparent) 25%,
      transparent 32% 70%,
      color-mix(in srgb, var(--stage-fg) 9%, transparent) 76%,
      transparent 84%
    );
  }
  .arm {
    position: absolute;
    inset: 0;
    overflow: visible;
    transform: rotate(var(--arm));
    transform-origin: 82% 16%;
    will-change: transform;
    cursor: grab;
    touch-action: none;
    outline: none;
  }
  .arm:active {
    cursor: grabbing;
  }
  .arm:focus-visible .arm-tube {
    stroke: var(--focus-ring);
  }
  .arm-shadow {
    fill: none;
    stroke: var(--scene-arm-shadow);
    stroke-width: 2.4;
    stroke-linecap: round;
    transform: translate(1.4px, 1.8px);
  }
  .arm-tube {
    fill: none;
    stroke: var(--scene-arm);
    stroke-width: 2;
    stroke-linecap: round;
  }
  .arm-weight {
    stroke: var(--scene-arm);
    stroke-width: 4.5;
    stroke-linecap: round;
  }
  .arm-base {
    fill: var(--scene-platter);
    stroke: var(--scene-arm);
    stroke-width: 1.4;
  }
  .arm-head {
    fill: var(--scene-arm);
  }
  .arm-cap {
    fill: var(--scene-arm);
  }
  .arm-hit {
    fill: none;
    stroke: transparent;
    stroke-width: 12;
    stroke-linecap: round;
  }
</style>
