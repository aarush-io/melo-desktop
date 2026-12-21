// One frame loop per scene. It runs only while `step` says something is still moving, and
// not at all while the window is hidden, so a paused or hidden scene costs nothing.

/** Calls `step(dtMs)` every frame until it returns false. Returns a function that stops it. */
export function startLoop(step: (dtMs: number) => boolean): () => void {
  let id = 0;
  let last = 0;
  const frame = (t: number) => {
    const dt = last ? Math.min(64, t - last) : 16;
    last = t;
    id = step(dt) ? requestAnimationFrame(frame) : 0;
  };
  id = requestAnimationFrame(frame);
  return () => cancelAnimationFrame(id);
}

export const prefersReducedMotion = () =>
  typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
