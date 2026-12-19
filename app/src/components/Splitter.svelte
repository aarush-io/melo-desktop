<script lang="ts">
  // The edge between two parts of the window, dragged (or moved with the arrow keys) to
  // make one wider. `grows` says which way: "right" for a part on the left of the edge.
  import { t } from "../lib/i18n.svelte";

  let {
    label,
    width,
    min,
    max,
    grows,
    onresize,
  }: {
    label: string;
    width: number;
    min: number;
    max: number;
    grows: "left" | "right";
    onresize: (px: number) => void;
  } = $props();

  let dragging = $state(false);

  function onpointerdown(e: PointerEvent) {
    if (e.button !== 0) return;
    e.preventDefault();
    const handle = e.currentTarget as HTMLElement;
    handle.setPointerCapture(e.pointerId);
    dragging = true;
    // A drag that slips off the edge mustn't select the page's text.
    document.body.style.userSelect = "none";
    const startX = e.clientX;
    const startWidth = width;
    const move = (m: PointerEvent) => {
      const moved = m.clientX - startX;
      onresize(startWidth + (grows === "right" ? moved : -moved));
    };
    const up = () => {
      dragging = false;
      document.body.style.userSelect = "";
      handle.removeEventListener("pointermove", move);
      handle.removeEventListener("pointerup", up);
      handle.removeEventListener("pointercancel", up);
    };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("pointerup", up);
    handle.addEventListener("pointercancel", up);
  }

  function onkeydown(e: KeyboardEvent) {
    const step = e.shiftKey ? 48 : 16;
    const wider = grows === "right" ? "ArrowRight" : "ArrowLeft";
    const narrower = grows === "right" ? "ArrowLeft" : "ArrowRight";
    if (e.key === wider) onresize(width + step);
    else if (e.key === narrower) onresize(width - step);
    else if (e.key === "Home") onresize(min);
    else if (e.key === "End") onresize(max);
    else return;
    e.preventDefault();
  }
</script>

<!-- A focusable separator is the ARIA pattern for a splitter. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class="splitter"
  class:dragging
  style={grows === "right" ? "right: -7px" : "left: -7px"}
  role="separator"
  aria-orientation="vertical"
  aria-label={t("Resize {part}", { part: label })}
  aria-valuenow={width}
  aria-valuemin={min}
  aria-valuemax={max}
  tabindex="0"
  {onpointerdown}
  {onkeydown}
></div>

<style>
  .splitter {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 14px;
    z-index: 6;
    cursor: col-resize;
    touch-action: none;
  }

  .splitter::after {
    content: "";
    position: absolute;
    top: 0;
    bottom: 0;
    left: 6px;
    width: 2px;
    background: transparent;
    transition: background-color var(--duration-fast) var(--ease-standard);
  }

  .splitter:hover::after,
  .splitter:focus-visible::after,
  .splitter.dragging::after {
    background: var(--text-muted);
  }

  .splitter:focus-visible {
    outline: none;
  }
</style>
