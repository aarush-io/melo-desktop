// Springs: the one source of Melo's movement. CSS gets them as `linear()` easings (written into
// tokens.css by `node scripts/check-motion.mjs --write`, and checked by `npm run check`), and
// script-led motion runs them live with `animateSpring`, which keeps its speed when interrupted.
// No imports, so the checks can load it on their own.

export interface Spring {
  stiffness: number;
  damping: number;
  mass: number;
}

/** The three springs Melo moves with. */
export const SPRINGS = {
  /** Quick and exact: toggles, menus, selection. No overshoot. */
  snappy: { stiffness: 520, damping: 46, mass: 1 },
  /** Soft and settled: sheets, views, colour. Barely overshoots. */
  gentle: { stiffness: 170, damping: 24, mass: 1 },
  /** Lively: a play button, a card landing. A small, single bounce. */
  bouncy: { stiffness: 300, damping: 17, mass: 1 },
} satisfies Record<string, Spring>;

export type SpringName = keyof typeof SPRINGS;

/** Where a spring from 0 to 1, starting at rest, is after `t` seconds. */
export function springAt(t: number, s: Spring): number {
  const w0 = Math.sqrt(s.stiffness / s.mass);
  const zeta = s.damping / (2 * Math.sqrt(s.stiffness * s.mass));
  if (zeta < 1) {
    const wd = w0 * Math.sqrt(1 - zeta * zeta);
    return 1 - Math.exp(-zeta * w0 * t) * (Math.cos(wd * t) + ((zeta * w0) / wd) * Math.sin(wd * t));
  }
  if (zeta === 1) return 1 - Math.exp(-w0 * t) * (1 + w0 * t);
  const r1 = -w0 * (zeta - Math.sqrt(zeta * zeta - 1));
  const r2 = -w0 * (zeta + Math.sqrt(zeta * zeta - 1));
  // x(0) = 0, x'(0) = 0 for 1 - x.
  const c2 = r1 / (r1 - r2);
  const c1 = 1 - c2;
  return 1 - (c1 * Math.exp(r1 * t) + c2 * Math.exp(r2 * t));
}

/** How long, in ms, until the spring stays within `eps` of its end. */
export function settleMs(s: Spring, eps = 0.002): number {
  let last = 0;
  for (let t = 0; t < 5; t += 0.001) {
    if (Math.abs(1 - springAt(t, s)) > eps) last = t;
  }
  return Math.round((last + 0.001) * 1000);
}

/** The spring as a CSS `linear()` easing, to use with a duration of `settleMs`. */
export function linearEasing(s: Spring, points = 32): string {
  const ms = settleMs(s);
  const out: string[] = [];
  for (let i = 0; i <= points; i++) {
    const v = i === points ? 1 : springAt(((i / points) * ms) / 1000, s);
    out.push(String(Math.round(v * 1000) / 1000));
  }
  return `linear(${out.join(", ")})`;
}

/** Moves a spring at `x`, with speed `v`, on by `dt` seconds towards `to`. */
export function stepSpring(x: number, v: number, to: number, s: Spring, dt: number): [number, number] {
  // Small fixed steps keep a stiff spring stable at any frame rate.
  while (dt > 0) {
    const h = Math.min(dt, 1 / 240);
    const a = (-s.stiffness * (x - to) - s.damping * v) / s.mass;
    v += a * h;
    x += v * h;
    dt -= h;
  }
  return [x, v];
}

/**
 * Runs a spring from `from` to `to`, calling `frame(value)` every animation frame. Returns a
 * stop function. Pass the velocity of an interrupted spring as `velocity` so the new one
 * carries on without a jolt; `done` gets the final value.
 */
export function animateSpring(
  from: number,
  to: number,
  frame: (value: number, velocity: number) => void,
  s: Spring = SPRINGS.gentle,
  velocity = 0,
  done?: () => void,
): () => void {
  let x = from;
  let v = velocity;
  let last = 0;
  let id = 0;
  const step = (now: number) => {
    const dt = last ? Math.min(0.064, (now - last) / 1000) : 1 / 60;
    last = now;
    [x, v] = stepSpring(x, v, to, s, dt);
    if (Math.abs(x - to) < 1e-3 * Math.max(1, Math.abs(to - from)) && Math.abs(v) < 1e-2) {
      frame(to, 0);
      done?.();
      return;
    }
    frame(x, v);
    id = requestAnimationFrame(step);
  };
  id = requestAnimationFrame(step);
  return () => cancelAnimationFrame(id);
}
