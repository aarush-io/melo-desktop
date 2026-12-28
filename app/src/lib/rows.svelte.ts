// Draws only the rows of a long list that are in view, with padding in place of the others,
// so a playlist of thousands scrolls like a short one. The rows are all the same height,
// which is measured, and each carries its place as `data-i`.

/** Shorter lists are drawn whole. */
const WHOLE = 150;
/** Rows drawn beyond each edge, so Tab and quick scrolling find the next ones there. */
const SPARE = 10;

export class RowWindow {
  private from = $state(0);
  private to = $state(60);
  private row = $state(0);
  private readonly count: () => number;

  constructor(count: () => number) {
    this.count = count;
  }

  get big(): boolean {
    return this.count() > WHOLE;
  }

  /** The first row to draw. */
  get start(): number {
    return this.big ? Math.min(this.from, Math.max(0, this.count() - 1)) : 0;
  }

  /** The row after the last one to draw. */
  get end(): number {
    return this.big ? Math.min(this.to, this.count()) : this.count();
  }

  get before(): string | undefined {
    return this.big ? `${this.start * this.row}px` : undefined;
  }

  get after(): string | undefined {
    return this.big ? `${(this.count() - this.end) * this.row}px` : undefined;
  }

  /** For `use:` on the element that holds the rows. It needs `tabindex="-1"`. */
  attach = (node: HTMLElement) => {
    let scroller: HTMLElement | null = node.parentElement;
    while (scroller && !/auto|scroll/.test(getComputedStyle(scroller).overflowY)) scroller = scroller.parentElement;
    const view = scroller ?? document.documentElement;

    const update = () => {
      const drawn = node.querySelectorAll<HTMLElement>(":scope > [data-i]");
      const first = drawn[0]?.getBoundingClientRect();
      const last = drawn[drawn.length - 1]?.getBoundingClientRect();
      if (!first || !last || !this.big) return;
      const height = (last.bottom - first.top) / drawn.length;
      // Hidden, as behind the full-screen song view.
      if (height <= 0) return;
      if (Math.abs(height - this.row) > 0.05) this.row = height;
      const box = view.getBoundingClientRect();
      const above = box.top - node.getBoundingClientRect().top;
      // Moved a few rows at a time, so not every scrolled pixel redraws.
      const from = Math.max(0, Math.floor((above / this.row - SPARE) / 4) * 4);
      const to = Math.max(from + 1, Math.ceil(((above + box.height) / this.row + SPARE) / 4) * 4);
      if (from === this.from && to === this.to) return;
      // A focused row that is about to go hands the focus to the list, so the next Tab goes
      // to the rows in view and not to the top of the window.
      const focused = document.activeElement?.closest<HTMLElement>("[data-i]");
      if (focused?.parentElement === node) {
        const i = Number(focused.dataset.i);
        if (i < from || i >= to) node.focus({ preventScroll: true });
      }
      this.from = from;
      this.to = to;
    };

    view.addEventListener("scroll", update, { passive: true });
    const sizes = new ResizeObserver(update);
    sizes.observe(view);
    sizes.observe(node);
    return {
      destroy() {
        view.removeEventListener("scroll", update);
        sizes.disconnect();
      },
    };
  };
}
