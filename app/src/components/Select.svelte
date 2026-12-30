<script lang="ts">
  // A dropdown drawn by Melo, so the open list wears the style (a native one is drawn by the
  // system and cannot). Keys: Up/Down move, Enter or Space picks, Escape closes, type to jump.
  import Icon from "./Icon.svelte";

  type Option = { value: string; label: string };
  let {
    value,
    options,
    onchange,
    label,
    labelledby,
  }: {
    value: string;
    options: Option[];
    onchange: (value: string) => void;
    label?: string;
    labelledby?: string;
  } = $props();

  let trigger: HTMLButtonElement | undefined = $state();
  let list: HTMLElement | undefined = $state();
  let isOpen = $state(false);
  let active = $state(0);
  let left = $state(0);
  let top = $state(0);
  let width = $state(0);
  let maxHeight = $state(280);
  /** Where the button was when the list opened. */
  let placedAt = 0;
  let typed = "";
  let typedAt = 0;
  const listId = `select-${Math.random().toString(36).slice(2, 8)}`;

  const current = $derived(options.find((o) => o.value === value) ?? options[0]);

  function place() {
    if (!trigger) return;
    const r = trigger.getBoundingClientRect();
    placedAt = r.top;
    const below = window.innerHeight - r.bottom - 12;
    const above = r.top - 12;
    const up = below < 180 && above > below;
    maxHeight = Math.max(120, Math.min(280, up ? above : below));
    width = Math.max(r.width, 160);
    left = Math.min(Math.max(8, r.right - width), window.innerWidth - width - 8);
    top = up ? r.top - 6 : r.bottom + 6;
    placeUp = up;
  }
  let placeUp = $state(false);

  function open() {
    if (isOpen) return;
    active = Math.max(0, options.findIndex((o) => o.value === value));
    place();
    isOpen = true;
  }

  function close(refocus = true) {
    isOpen = false;
    if (refocus) trigger?.focus();
  }

  function choose(i: number) {
    const o = options[i];
    close();
    if (o && o.value !== value) onchange(o.value);
  }

  /** Puts the list above everything. Inside a dialog with a blur, as Settings has in Liquid
   * Glass, a fixed place would count from the dialog instead of the window. */
  function onTop(node: HTMLElement) {
    if (node.showPopover) node.showPopover();
    else document.body.append(node);
    return { destroy: () => node.remove() };
  }

  $effect(() => {
    if (!isOpen || !list) return;
    list.focus({ preventScroll: true });
    list.querySelector<HTMLElement>(`[data-i="${active}"]`)?.scrollIntoView({ block: "nearest" });
  });

  function onTriggerKey(e: KeyboardEvent) {
    if (e.key === "ArrowDown" || e.key === "ArrowUp" || e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      open();
    }
  }

  function onListKey(e: KeyboardEvent) {
    const n = options.length;
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      close();
    } else if (e.key === "Tab") {
      close(false);
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      active = Math.min(n - 1, active + 1);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      active = Math.max(0, active - 1);
    } else if (e.key === "Home" || e.key === "End") {
      e.preventDefault();
      active = e.key === "Home" ? 0 : n - 1;
    } else if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      choose(active);
    } else if (e.key.length === 1 && !e.ctrlKey && !e.metaKey) {
      const now = Date.now();
      typed = now - typedAt > 700 ? e.key.toLowerCase() : typed + e.key.toLowerCase();
      typedAt = now;
      const hit = options.findIndex((o) => o.label.toLowerCase().startsWith(typed));
      if (hit >= 0) active = hit;
    }
  }
</script>

<svelte:window
  onpointerdown={(e) => {
    if (isOpen && !list?.contains(e.target as Node) && !trigger?.contains(e.target as Node)) close(false);
  }}
  onscrollcapture={() => {
    // The list doesn't follow its button. Only a real move counts: other things scroll too,
    // and news of a scroll from before the click can come late.
    if (isOpen && trigger && Math.abs(trigger.getBoundingClientRect().top - placedAt) > 2) close(false);
  }}
  onresize={() => close(false)}
  onblur={() => close(false)}
/>

<button
  type="button"
  class="select"
  bind:this={trigger}
  role="combobox"
  aria-haspopup="listbox"
  aria-expanded={isOpen}
  aria-controls={listId}
  aria-label={label}
  aria-labelledby={labelledby}
  onclick={() => (isOpen ? close() : open())}
  onkeydown={onTriggerKey}
>
  <span class="value">{current?.label ?? ""}</span>
  <Icon name="down" size={16} />
</button>

{#if isOpen}
  <!-- svelte-ignore a11y_interactive_supports_focus -->
  <div
    class="list"
    class:up={placeUp}
    id={listId}
    role="listbox"
    tabindex="-1"
    popover="manual"
    use:onTop
    bind:this={list}
    style:left={`${left}px`}
    style:top={`${top}px`}
    style:min-width={`${width}px`}
    style:max-height={`${maxHeight}px`}
    aria-activedescendant={`${listId}-${active}`}
    onkeydown={onListKey}
  >
    {#each options as o, i (o.value)}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <div
        id={`${listId}-${i}`}
        data-i={i}
        role="option"
        aria-selected={o.value === value}
        class:active={i === active}
        class:chosen={o.value === value}
        onpointermove={() => (active = i)}
        onclick={() => choose(i)}
      >
        <span>{o.label}</span>
        {#if o.value === value}<Icon name="check" size={16} />{/if}
      </div>
    {/each}
  </div>
{/if}

<style>
  .select {
    display: inline-flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    min-width: 140px;
    padding: var(--space-1) var(--space-2) var(--space-1) var(--space-3);
    border: var(--border-width) solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    color: var(--text-primary);
    font: inherit;
    cursor: pointer;
  }

  .select:hover {
    background: var(--surface-3);
  }

  .select[aria-expanded="true"] {
    border-color: var(--accent);
  }

  .value {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .list {
    position: fixed;
    right: auto;
    bottom: auto;
    margin: 0;
    /* Above menus, the full-screen song view and Settings; under tooltips. */
    z-index: 280;
    overflow-y: auto;
    padding: var(--space-1);
    border: var(--border-width) solid var(--border);
    border-radius: var(--radius-md);
    background: var(--float-bg);
    backdrop-filter: var(--float-blur);
    box-shadow: var(--shadow-menu), var(--rim);
    outline: none;
    animation: pop var(--duration-fast) var(--ease-standard);
  }

  .list.up {
    transform: translateY(-100%);
  }

  [role="option"] {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-sm);
    color: var(--text-primary);
    font-size: var(--text-sm);
    cursor: pointer;
  }

  [role="option"].active {
    background: var(--surface-3);
  }

  [role="option"].chosen {
    color: var(--accent);
    font-weight: var(--weight-medium);
  }

  @keyframes pop {
    from {
      opacity: 0;
    }
  }
</style>
