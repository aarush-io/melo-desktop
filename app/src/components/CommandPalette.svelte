<script lang="ts" module>
  export interface Command {
    id: string;
    /** English text, shown through t(). */
    label: string;
    /** The shortcut that does the same, shown at the right. */
    keys?: string;
    /** Shown beside the label, like "Settings". */
    group?: string;
    /** Other words that find it. */
    words?: string;
    run: () => void;
  }
</script>

<script lang="ts">
  // Ctrl+K: type a few letters of anything Melo can do and press Enter. What doesn't
  // match a command can be searched for instead.
  import { t } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";

  let {
    commands,
    onsearch,
    onclose,
  }: { commands: Command[]; onsearch: (query: string) => void; onclose: () => void } = $props();

  let query = $state("");
  let picked = $state(0);
  let input: HTMLInputElement | undefined = $state();
  let list: HTMLElement | undefined = $state();

  // Focus goes back where it was when the palette closes.
  const before = document.activeElement as HTMLElement | null;
  $effect(() => {
    input?.focus();
    return () => before?.focus?.();
  });

  type Row = { id: string; label: string; keys?: string; group?: string; words?: string; run: () => void; search?: boolean };

  const rows = $derived.by((): Row[] => {
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    const found = commands
      .map((c) => ({ ...c, label: t(c.label), group: c.group ? t(c.group) : undefined }))
      // A setting only shows once something is typed, so the empty palette stays short.
      .filter((c) => !(c.group && !words.length))
      .filter((c) => words.every((w) => `${c.label} ${c.words ?? ""}`.toLowerCase().includes(w)));
    const q = query.trim();
    if (!q) return found;
    return [
      ...found,
      {
        id: "search-for",
        label: t("Search for “{query}”", { query: q }),
        run: () => onsearch(q),
        search: true,
      },
    ];
  });

  $effect(() => {
    void query;
    picked = 0;
  });

  function run(row: Row | undefined) {
    if (!row) return;
    onclose();
    row.run();
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      onclose();
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      picked = Math.min(rows.length - 1, picked + 1);
      scrollPicked();
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      picked = Math.max(0, picked - 1);
      scrollPicked();
    } else if (e.key === "Enter") {
      e.preventDefault();
      run(rows[picked]);
    }
  }

  function scrollPicked() {
    queueMicrotask(() => list?.querySelector(".picked")?.scrollIntoView({ block: "nearest" }));
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={onclose}>
  <div
    class="palette"
    role="dialog"
    aria-modal="true"
    aria-label={t("Commands")}
    tabindex="-1"
    onclick={(e) => e.stopPropagation()}
  >
    <div class="field">
      <Icon name="command" size={18} />
      <input
        bind:this={input}
        bind:value={query}
        {onkeydown}
        placeholder={t("Type a command, or something to search for")}
        aria-label={t("Commands")}
        aria-controls="palette-list"
        aria-activedescendant={rows[picked] ? `palette-${rows[picked]?.id}` : undefined}
        role="combobox"
        aria-expanded="true"
        autocomplete="off"
        spellcheck="false"
      />
      <kbd>Esc</kbd>
    </div>
    <ul id="palette-list" role="listbox" bind:this={list}>
      {#each rows as row, i (row.id)}
        <li
          id={`palette-${row.id}`}
          role="option"
          aria-selected={i === picked}
          class:picked={i === picked}
          onmousemove={() => (picked = i)}
          onclick={() => run(row)}
        >
          {#if row.search}<Icon name="search" size={16} />{/if}
          <span class="label">{row.label}</span>
          {#if row.group}<span class="group">{row.group}</span>{/if}
          {#if row.keys}<kbd>{row.keys}</kbd>{/if}
        </li>
      {:else}
        <li class="none">{t("Nothing matches.")}</li>
      {/each}
    </ul>
  </div>
</div>

<style>
  .group {
    margin-left: auto;
    color: var(--text-muted);
    font-size: var(--text-xs);
  }

  .scrim {
    position: fixed;
    inset: 0;
    /* Above the full-screen song view (200), under Settings (250). */
    z-index: 240;
    display: flex;
    justify-content: center;
    align-items: flex-start;
    padding-top: 12vh;
    background: var(--scrim);
    animation: fade var(--duration-fast) var(--ease-standard);
  }

  .palette {
    width: min(600px, calc(100vw - 48px));
    max-height: 60vh;
    display: flex;
    flex-direction: column;
    border-radius: var(--radius-card);
    border: var(--border-width) solid var(--border);
    background: var(--float-bg);
    backdrop-filter: var(--float-blur);
    box-shadow: var(--shadow-dialog), var(--rim);
    overflow: hidden;
    animation: rise var(--duration-normal) var(--ease-emphasized);
  }

  .field {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: 0 var(--space-4);
    height: 56px;
    color: var(--text-muted);
    border-bottom: var(--border-width) solid var(--border);
  }

  input,
  input:hover,
  input:focus {
    flex: 1;
    min-width: 0;
    border: none;
    outline: none;
    box-shadow: none;
    background: transparent;
    color: var(--text-primary);
    font-size: var(--text-lg);
  }

  ul {
    margin: 0;
    padding: var(--space-2);
    list-style: none;
    overflow-y: auto;
  }

  li {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-md);
    cursor: pointer;
  }

  li.picked {
    background: var(--surface-3);
  }

  .label {
    flex: 1;
  }

  li.none {
    color: var(--text-muted);
    cursor: default;
  }

  kbd {
    font-family: inherit;
    font-size: var(--text-xs);
    color: var(--text-muted);
    padding: 1px 6px;
    border: var(--border-width) solid var(--border);
    border-radius: var(--radius-sm);
    white-space: nowrap;
  }

  @keyframes fade {
    from {
      opacity: 0;
    }
  }

  @keyframes rise {
    from {
      transform: translateY(8px);
      opacity: 0;
    }
  }
</style>
