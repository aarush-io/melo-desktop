<script lang="ts">
  // The sidebar: the main screens, the listener's pins, and Together and Settings at the
  // foot. It folds to a rail of icons from the title bar, by Ctrl+B, or when the window is
  // narrow.
  import { t } from "../lib/i18n.svelte";
  import { ctrl } from "../lib/keys";
  import { layout, SIDEBAR_MAX, SIDEBAR_MIN } from "../lib/layout.svelte";
  import { nav, type Screen } from "../lib/nav.svelte";
  import Icon, { type IconName } from "./Icon.svelte";
  import Pins from "./Pins.svelte";
  import Splitter from "./Splitter.svelte";

  let {
    pageOpen,
    onpick,
  }: {
    /** Whether a page is open over the screen, so its sidebar entry isn't "the page". */
    pageOpen: boolean;
    onpick: (screen: Screen) => void;
  } = $props();

  type Entry = { id: Screen; label: string; icon: IconName; key?: string };

  const main: Entry[] = [
    { id: "home", label: "Home", icon: "home", key: "Alt+1" },
    { id: "search", label: "Search", icon: "search", key: "Alt+2" },
    { id: "library", label: "Library", icon: "library", key: "Alt+3" },
  ];
  const foot: Entry[] = [
    { id: "together", label: "Together", icon: "users" },
    { id: "settings", label: "Settings", icon: "settings", key: `${ctrl}+,` },
  ];
</script>

{#snippet item(entry: Entry)}
  <button
    class="nav-item"
    class:active={nav.screen === entry.id}
    aria-current={nav.screen === entry.id && !pageOpen ? "page" : undefined}
    title={layout.rail ? t(entry.label) + (entry.key ? ` (${entry.key})` : "") : entry.key}
    onclick={() => onpick(entry.id)}
  >
    <!-- The highlight is one shape that glides to the picked screen (a view transition). -->
    {#if nav.screen === entry.id}<span class="pill" style:view-transition-name="nav-pill"></span>{/if}
    <!-- Its own layer too, so the gliding highlight passes under it, not over it. -->
    <span class="label" style:view-transition-name={`nav-${entry.id}`}>
      <Icon name={entry.icon} size={20} />
      {#if !layout.rail}<span>{t(entry.label)}</span>{/if}
    </span>
  </button>
{/snippet}

<nav class="sidebar" class:rail={layout.rail} aria-label={t("Main")}>
  {#each main as entry (entry.id)}
    {@render item(entry)}
  {/each}
  <Pins />
  <span class="grow"></span>
  {#each foot as entry (entry.id)}
    {@render item(entry)}
  {/each}
  {#if !layout.rail}
    <Splitter
      label={t("Sidebar")}
      width={layout.sidebarWidth}
      min={SIDEBAR_MIN}
      max={SIDEBAR_MAX}
      grows="right"
      onresize={(px) => layout.setSidebarWidth(px)}
    />
  {/if}
</nav>

<style>
  .sidebar {
    grid-area: sidebar;
    position: relative;
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    min-height: 0;
    padding: var(--space-4) var(--space-3);
    background: var(--surface-1);
    border-right: var(--border-width) solid var(--border);
  }

  .grow {
    flex: 1 0 var(--space-4);
  }

  .nav-item {
    position: relative;
    isolation: isolate;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    height: 42px;
    text-align: left;
    padding: 0 var(--space-4);
    border: none;
    border-radius: var(--radius-pill);
    background: transparent;
    color: var(--text-secondary);
    font-weight: var(--weight-medium);
    cursor: pointer;
    transition:
      background-color var(--duration-fast) var(--ease-standard),
      color var(--duration-fast) var(--ease-standard);
  }

  .rail .nav-item {
    justify-content: center;
    padding: 0;
    width: 44px;
    align-self: center;
  }

  .nav-item:hover {
    background: var(--surface-2);
    color: var(--text-primary);
  }

  .label {
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }

  .pill {
    position: absolute;
    inset: 0;
    z-index: -1;
    border-radius: inherit;
    background: var(--surface-3);
  }

  .nav-item.active {
    color: var(--text-primary);
    font-weight: var(--weight-bold);
  }
</style>
