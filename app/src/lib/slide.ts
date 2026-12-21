// Makes the highlight of every segmented control (.tab-strip) glide to the choice picked,
// instead of jumping. It measures the selected button of each strip and sets four variables
// on it; the drawing is in ui.css, and a style can change how it looks and moves.
//
// Work is batched into one animation frame, and a strip is only touched when its numbers
// change, so a burst of page changes costs one pass.

const PICKED = "button.selected, button[aria-selected='true'], button[aria-checked='true']";
const placed = new WeakMap<HTMLElement, string>();
let queued = false;

function measure(strip: HTMLElement) {
  const on = strip.querySelector<HTMLElement>(PICKED);
  const box = on ? `${on.offsetLeft},${on.offsetTop},${on.offsetWidth},${on.offsetHeight}` : "";
  const before = placed.get(strip);
  if (before === box) return;
  placed.set(strip, box);
  if (!on) {
    strip.style.removeProperty("--ind-w");
    strip.style.removeProperty("--ind-h");
    return;
  }
  strip.style.setProperty("--ind-x", `${on.offsetLeft}px`);
  strip.style.setProperty("--ind-y", `${on.offsetTop}px`);
  strip.style.setProperty("--ind-w", `${on.offsetWidth}px`);
  strip.style.setProperty("--ind-h", `${on.offsetHeight}px`);
  // Glide only after the first placement, so a strip does not slide in from the corner.
  if (before === undefined) {
    requestAnimationFrame(() => requestAnimationFrame(() => strip.classList.add("glides")));
  }
}

function refresh() {
  queued = false;
  document.querySelectorAll<HTMLElement>(".tab-strip").forEach(measure);
}

function schedule() {
  if (queued) return;
  queued = true;
  requestAnimationFrame(refresh);
}

export function startSliding() {
  schedule();
  new MutationObserver(schedule).observe(document.body, {
    subtree: true,
    childList: true,
    attributes: true,
    attributeFilter: ["class", "aria-selected", "aria-checked"],
  });
  window.addEventListener("resize", schedule);
}
