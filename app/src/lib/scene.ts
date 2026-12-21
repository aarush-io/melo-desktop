// The numbers behind the song-view scenes: how fast a record turns, where the tonearm is,
// how much tape is on each reel. Plain functions with no imports, so they can be tested on
// their own (scripts/check-scenes.mjs) and every scene reads the same truth.

/** One turn takes 5 s: a real 33⅓ rpm (1.8 s) looks frantic on a screen. */
export const DEG_PER_MS = 360 / 5000;
/** How long a platter takes to get up to speed or wind down (a time constant, in ms). */
export const SPIN_EASE_MS = 700;
/** How fast the tonearm settles on its target (a time constant, in ms). */
export const ARM_EASE_MS = 320;

/** Tonearm angles in degrees about its pivot: lifted off, on the outer groove, at the label. */
export const ARM_REST = -32;
export const ARM_START = -18;
export const ARM_END = 4;

export const clamp01 = (n: number) => (n < 0 ? 0 : n > 1 ? 1 : n);

/** Moves `current` towards `target` exponentially; the result does not depend on frame rate. */
export function easeToward(current: number, target: number, dtMs: number, tauMs: number): number {
  if (dtMs <= 0) return current;
  return current + (target - current) * (1 - Math.exp(-dtMs / tauMs));
}

/** How far through the song we are, 0 to 1. */
export function progressOf(positionMs: number, durationMs: number): number {
  return durationMs > 0 ? clamp01(positionMs / durationMs) : 0;
}

/** Where the tonearm should be: on the groove while playing, lifted otherwise. */
export function armTarget(progress: number, onRecord: boolean): number {
  return onRecord ? ARM_START + clamp01(progress) * (ARM_END - ARM_START) : ARM_REST;
}

/** The arm's angle back to a position in the song, for dragging it. */
export function progressFromArm(angle: number): number {
  return clamp01((angle - ARM_START) / (ARM_END - ARM_START));
}

/** Platter speed in degrees per ms, easing towards turning (playing) or stopped. */
export function spinSpeed(speed: number, playing: boolean, dtMs: number): number {
  const next = easeToward(speed, playing ? DEG_PER_MS : 0, dtMs, SPIN_EASE_MS);
  return !playing && next < 0.0005 ? 0 : next;
}

/** True once nothing is moving any more, so the frame loop can stop. */
export function settled(speed: number, arm: number, target: number, playing: boolean): boolean {
  return !playing && speed === 0 && Math.abs(arm - target) < 0.01;
}

/**
 * Tape radii for the two reels, as fractions of a full reel's radius. The tape keeps its
 * area (it only moves from one reel to the other), so the radius goes with the square root.
 */
export function reelRadii(progress: number, hub = 0.38): { left: number; right: number } {
  const p = clamp01(progress);
  const r = (share: number) => Math.sqrt(hub * hub + (1 - hub * hub) * share);
  return { left: r(1 - p), right: r(p) };
}

/** The mechanical counter: elapsed time as m:ss. */
export function counter(positionMs: number): string {
  const s = Math.max(0, Math.floor(positionMs / 1000));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

export interface Band {
  /** 0 to 1 along the record, outside to inside. */
  from: number;
  to: number;
}

/** Where each track of an album sits on the record, in proportion to its length. */
export function bands(durationsMs: number[]): Band[] {
  const total = durationsMs.reduce((a, b) => a + Math.max(0, b), 0);
  if (total <= 0) return [];
  let at = 0;
  return durationsMs.map((d) => {
    const from = at / total;
    at += Math.max(0, d);
    return { from, to: at / total };
  });
}

/** Which dot of a grid is lit: brightness (0 to 1) against a ramp that is the same on every frame. */
export function dotRadius(brightness: number, cell: number): number {
  return cell * 0.5 * Math.sqrt(clamp01(brightness)) * 0.92;
}
