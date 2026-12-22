<script lang="ts">
  // A small picture of a style, drawn live from its own tokens: it carries the same
  // data-theme, data-style and data-glass as the root element would, so the colours, corners
  // and surfaces on it are the real ones, not a screenshot that goes out of date.
  import { onThemeChange, resolvedTheme } from "../lib/theme";
  import type { Style } from "../lib/types";

  let { style, frosted = false, pack }: { style: Style; frosted?: boolean; pack?: string } = $props();

  let mode = $state(resolvedTheme());
  $effect(() => onThemeChange(() => (mode = resolvedTheme())));
</script>

<span
  class="preview"
  class:pack-preview={!!pack}
  data-pack={pack}
  aria-hidden="true"
  data-theme={mode}
  data-style={style}
  data-glass={style === "liquid_glass" ? (frosted ? "frosted" : "clear") : undefined}
>
  <span class="side">
    <i class="dot"></i>
    <i class="line"></i>
    <i class="line short"></i>
  </span>
  <span class="main">
    <i class="title"></i>
    <span class="card">
      <i class="button"></i>
      <i class="line"></i>
    </span>
    <i class="track"><i class="fill"></i></i>
  </span>
</span>

<style>
  .preview {
    display: grid;
    grid-template-columns: 28% 1fr;
    gap: var(--space-2);
    width: 100%;
    height: 84px;
    padding: var(--space-2);
    overflow: hidden;
    border-radius: var(--radius-md);
    background: var(--bg);
    color: var(--text-primary);
  }

  /* Liquid Glass draws over a picture; with no cover to hand, a little of Melo's mint. */
  .preview[data-style="liquid_glass"] {
    background:
      radial-gradient(circle at 15% 20%, color-mix(in srgb, var(--brand-deep) 75%, transparent), transparent 60%),
      radial-gradient(circle at 90% 95%, color-mix(in srgb, var(--accent) 45%, transparent), transparent 55%),
      var(--glass-base);
  }

  i {
    display: block;
  }

  .side,
  .main {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    min-width: 0;
  }

  .side {
    padding: var(--space-1);
    border: var(--border-width) solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--surface-1);
  }

  .dot {
    width: 10px;
    height: 10px;
    border-radius: var(--radius-round);
    background: var(--selected-bg);
  }

  .line {
    height: 4px;
    border-radius: var(--radius-pill);
    background: var(--text-muted);
  }

  .line.short {
    width: 60%;
  }

  .title {
    width: 45%;
    height: 7px;
    border-radius: var(--radius-pill);
    background: var(--text-primary);
  }

  .card {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    padding: var(--space-1) var(--space-2);
    border: var(--border-width) solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--surface-1);
  }

  .button {
    width: 36%;
    height: 8px;
    border-radius: var(--radius-pill);
    background: var(--selected-bg);
  }

  .track {
    height: 4px;
    margin-top: auto;
    border-radius: var(--radius-pill);
    background: var(--surface-3);
  }

  .fill {
    width: 40%;
    height: 100%;
    border-radius: inherit;
    background: var(--selected-bg);
  }
</style>
