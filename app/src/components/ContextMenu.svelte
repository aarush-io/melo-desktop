<script lang="ts">
  // Draws the right-click menu from the menu store. Arrow keys move, Enter picks, Escape,
  // a click elsewhere, scrolling or leaving the window closes it.
  import { menu } from "../lib/menu.svelte";
  import Icon from "./Icon.svelte";

  let box: HTMLElement | undefined = $state();
  let picked = $state(0);
  let left = $state(0);
  let top = $state(0);
  const before = document.activeElement as HTMLElement | null;

  const open = $derived(menu.open);

  // Keep the menu inside the window, flipping it left or up near the edges.
  $effect(() => {
    if (!open || !box) return;
    const w = box.offsetWidth;
    const h = box.offsetHeight;
    left = open.x + w > window.innerWidth - 8 ? Math.max(8, open.x - w) : open.x;
    top = open.y + h > window.innerHeight - 8 ? Math.max(8, open.y - h) : open.y;
    picked = 0;
    box.querySelector<HTMLElement>("button")?.focus();
  });

  function close() {
    menu.close();
    before?.focus?.();
  }

  function run(i: number) {
    const entry = open?.entries[i];
    if (entry?.dimmed) return;
    menu.close();
    entry?.run();
  }

  function onkeydown(e: KeyboardEvent) {
    if (!open) return;
    const n = open.entries.length;
    if (e.key === "Escape" || e.key === "Tab") {
      e.preventDefault();
      close();
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      picked = (picked + (e.key === "ArrowDown" ? 1 : n - 1)) % n;
      box?.querySelectorAll<HTMLElement>("button")[picked]?.focus();
    } else if (e.key === "Home" || e.key === "End") {
      e.preventDefault();
      picked = e.key === "Home" ? 0 : n - 1;
      box?.querySelectorAll<HTMLElement>("button")[picked]?.focus();
    }
  }
</script>

<svelte:window
  onpointerdown={(e) => {
    if (open && !box?.contains(e.target as Node)) menu.close();
  }}
  onblur={() => menu.close()}
  onresize={() => menu.close()}
/>
<svelte:document onscroll={() => menu.close()} />

{#if open}
  <!-- svelte-ignore a11y_interactive_supports_focus -->
  <div
    class="context-menu"
    role="menu"
    bind:this={box}
    style:left={`${left}px`}
    style:top={`${top}px`}
    {onkeydown}
    oncontextmenu={(e) => e.preventDefault()}
  >
    {#each open.entries as entry, i (i)}
      {#if entry.divider}<hr />{/if}
      <button
        role="menuitem"
        tabindex={i === picked ? 0 : -1}
        aria-disabled={entry.dimmed ? true : undefined}
        onclick={() => run(i)}
        onfocus={() => (picked = i)}
      >
        <span class="icon">{#if entry.icon}<Icon name={entry.icon} size={16} full={entry.full} />{/if}</span>
        <span class="words"
          >{entry.label}{#if entry.dimmed}<small>{entry.dimmed}</small>{/if}</span
        >
      </button>
    {/each}
  </div>
{/if}

<style>
  .context-menu {
    position: fixed;
    /* Above the full-screen song view (200) and Settings (250), under tooltips (300). */
    z-index: 270;
    min-width: 220px;
    max-width: 320px;
    padding: var(--space-1);
    border-radius: var(--radius-md);
    border: var(--border-width) solid var(--border);
    background: var(--float-bg);
    backdrop-filter: var(--float-blur);
    box-shadow: var(--shadow-menu), var(--rim);
    animation: pop var(--duration-fast) var(--ease-standard);
  }

  .words {
    display: flex;
    flex-direction: column;
    text-align: left;
  }

  .words small {
    color: var(--text-secondary);
    font-size: var(--text-xs);
  }

  button[aria-disabled="true"] {
    color: var(--text-secondary);
    cursor: default;
  }

  button {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    width: 100%;
    padding: var(--space-2) var(--space-3);
    border: none;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text-primary);
    font-size: var(--text-sm);
    text-align: left;
    cursor: pointer;
  }

  button:hover,
  button:focus-visible {
    background: var(--surface-3);
    outline: none;
  }

  .icon {
    display: grid;
    width: 16px;
    color: var(--text-secondary);
  }

  hr {
    margin: var(--space-1) var(--space-2);
    border: none;
    border-top: var(--border-width) solid var(--border);
  }

  @keyframes pop {
    from {
      opacity: 0;
      transform: scale(0.97);
    }
  }
</style>
