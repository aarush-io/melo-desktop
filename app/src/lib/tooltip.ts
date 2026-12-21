// Tooltips drawn by Melo. The system's own tip (from a title attribute) is plain, ignores the
// style, and cannot be changed, so the first time an element with a title is pointed at, its
// title moves to data-tip (and becomes the accessible name if it has none), and a styled tip
// shows after a short pause.

const DELAY = 450;
let tip: HTMLDivElement | null = null;
let timer = 0;
let current: HTMLElement | null = null;

function adopt(el: HTMLElement): string | null {
  const title = el.getAttribute("title");
  if (title !== null) {
    el.removeAttribute("title");
    if (title.trim()) {
      el.dataset.tip = title;
      if (!el.hasAttribute("aria-label") && !el.hasAttribute("aria-labelledby") && !el.textContent?.trim()) {
        el.setAttribute("aria-label", title);
      }
    } else {
      delete el.dataset.tip;
    }
  }
  return el.dataset.tip ?? null;
}

function hide() {
  window.clearTimeout(timer);
  current = null;
  tip?.classList.remove("on");
}

function show(el: HTMLElement, text: string) {
  if (!tip) {
    tip = document.createElement("div");
    tip.className = "tooltip";
    tip.setAttribute("role", "tooltip");
    document.body.append(tip);
  }
  tip.textContent = text;
  tip.style.left = "0px";
  tip.style.top = "0px";
  tip.classList.add("on");
  const r = el.getBoundingClientRect();
  const w = tip.offsetWidth;
  const h = tip.offsetHeight;
  const below = r.top < h + 16;
  const x = Math.min(Math.max(8, r.left + r.width / 2 - w / 2), window.innerWidth - w - 8);
  const y = below ? Math.min(r.bottom + 8, window.innerHeight - h - 8) : r.top - h - 8;
  tip.style.left = `${x}px`;
  tip.style.top = `${y}px`;
}

function enter(e: Event) {
  const from = e.target instanceof Element ? e.target : null;
  const el = from?.closest<HTMLElement>("[title], [data-tip]") ?? null;
  if (!el || el === current) return;
  hide();
  const text = adopt(el);
  if (!text) return;
  current = el;
  timer = window.setTimeout(() => current === el && show(el, text), e.type === "focusin" ? 0 : DELAY);
}

export function startTooltips() {
  document.addEventListener("mouseover", enter);
  document.addEventListener("focusin", (e) => {
    if ((e.target as HTMLElement | null)?.matches?.(":focus-visible")) enter(e);
  });
  document.addEventListener("mouseout", (e) => {
    if (current && !current.contains(e.relatedTarget as Node | null)) hide();
  });
  document.addEventListener("focusout", hide);
  document.addEventListener("pointerdown", hide, true);
  document.addEventListener("keydown", hide, true);
  document.addEventListener("scroll", hide, true);
  window.addEventListener("blur", hide);
}
