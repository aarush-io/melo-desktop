<script lang="ts">
  // A tape deck. The two reels hold the tape: the left one shrinks and the right one grows as
  // the song goes, so how far through it is can be seen without reading a number.
  import { startLoop, prefersReducedMotion } from "../../lib/loop";
  import type { Clock } from "../../lib/clock";
  import { counter, easeToward, progressOf, reelRadii, spinSpeed } from "../../lib/scene";
  import { t } from "../../lib/i18n.svelte";
  import Cover from "../Cover.svelte";
  import { songFallback } from "../../lib/cover-fallback";
  import type { Track } from "../../lib/types";

  let { track, playing, clock }: { track: Track; playing: boolean; clock: Clock } = $props();

  let root: HTMLElement;
  let time = $state("0:00");
  const reduced = prefersReducedMotion();
  let angle = 0;
  let speed = 0;
  let left = 1;
  let right = 0.38;

  function draw() {
    root.style.setProperty("--spin", `${angle}deg`);
    root.style.setProperty("--tape-left", String(left));
    root.style.setProperty("--tape-right", String(right));
  }

  $effect(() => {
    void track.id;
    const seconds = () => {
      const label = counter(clock.now());
      if (label !== time) time = label;
    };
    if (reduced) {
      const tick = setInterval(() => {
        const r = reelRadii(progressOf(clock.now(), track.duration_ms));
        left = r.left;
        right = r.right;
        draw();
        seconds();
      }, 500);
      return () => clearInterval(tick);
    }
    return startLoop((dt) => {
      const r = reelRadii(progressOf(clock.now(), track.duration_ms));
      left = easeToward(left, r.left, dt, 200);
      right = easeToward(right, r.right, dt, 200);
      speed = spinSpeed(speed, playing, dt);
      angle = (angle + speed * dt * 2.4) % 360;
      draw();
      seconds();
      return playing || speed > 0;
    });
  });
</script>

<div class="deck" bind:this={root} aria-label={t("Tape deck")}>
  <div class="shell">
    <div class="inlay">
      <div class="art"><Cover art={track.art} url={track.art_url} fallback={songFallback(track)} size="fill" label={track.album ?? ""} /></div>
      <div class="lines">
        <b>{track.title}</b>
        <span>{track.artist}</span>
      </div>
    </div>
    <div class="window">
      {#each ["l", "r"] as side (side)}
        <div class="reel {side}">
          <i class="tape"></i>
          <i class="hub">
            <u></u><u></u><u></u><u></u><u></u><u></u>
          </i>
        </div>
      {/each}
      <div class="counter" aria-hidden="true">{time}</div>
    </div>
  </div>
</div>

<style>
  .deck {
    width: 100%;
    --spin: 0deg;
    --tape-left: 1;
    --tape-right: 0.38;
  }
  .shell {
    aspect-ratio: 1.6;
    display: grid;
    grid-template-rows: 46% 1fr;
    gap: 5%;
    padding: 6%;
    border-radius: var(--radius-card);
    background: var(--scene-platter);
    border: calc(var(--border-width) * 2) solid var(--scene-groove);
    box-shadow: var(--shadow-art);
    box-sizing: border-box;
  }
  .inlay {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 5%;
    align-items: center;
    padding: 4%;
    border-radius: var(--radius-sm);
    background: color-mix(in srgb, var(--scene-glow) 55%, var(--stage-fg));
    color: var(--stage-bg);
    min-width: 0;
  }
  .art {
    height: 100%;
    aspect-ratio: 1;
    min-height: 0;
  }
  .art :global(.cover) {
    width: 100%;
    height: 100%;
    border-radius: var(--radius-sm);
  }
  .art :global(img) {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .lines {
    display: grid;
    gap: 2px;
    min-width: 0;
    text-align: left;
  }
  .lines b,
  .lines span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .lines b {
    font-family: var(--font-display);
    font-size: var(--text-md);
  }
  .lines span {
    font-size: var(--text-sm);
    opacity: 0.8;
  }
  .window {
    position: relative;
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 0 8%;
    border-radius: var(--radius-pill);
    background: var(--scene-window);
    min-height: 0;
  }
  .reel {
    position: relative;
    height: 100%;
    aspect-ratio: 1;
    display: grid;
    place-items: center;
  }
  .tape {
    position: absolute;
    border-radius: 50%; /* a record and a reel are round in every style */
    background: var(--scene-tape);
    aspect-ratio: 1;
  }
  .l .tape {
    height: calc(100% * var(--tape-left));
  }
  .r .tape {
    height: calc(100% * var(--tape-right));
  }
  .hub {
    position: relative;
    height: 38%;
    aspect-ratio: 1;
    border-radius: 50%; /* a record and a reel are round in every style */
    background: var(--scene-reel);
    border: calc(var(--border-width) * 2) solid var(--scene-arm);
    box-sizing: border-box;
    transform: rotate(var(--spin));
    will-change: transform;
  }
  .hub u {
    position: absolute;
    left: 50%;
    top: 8%;
    width: 8%;
    height: 34%;
    margin-left: -4%;
    background: var(--scene-arm);
    transform-origin: 50% 142%;
  }
  .hub u:nth-child(2) { transform: rotate(60deg); }
  .hub u:nth-child(3) { transform: rotate(120deg); }
  .hub u:nth-child(4) { transform: rotate(180deg); }
  .hub u:nth-child(5) { transform: rotate(240deg); }
  .hub u:nth-child(6) { transform: rotate(300deg); }
  .counter {
    position: absolute;
    left: 50%;
    bottom: 6%;
    transform: translateX(-50%);
    padding: 1px 8px;
    border-radius: var(--radius-sm);
    background: var(--scene-platter);
    color: var(--stage-fg);
    font-variant-numeric: tabular-nums;
    font-size: var(--text-xs);
  }
</style>
