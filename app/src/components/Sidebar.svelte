<script lang="ts">
  // The sidebar: Melo's mark, the main screens, and Together and Settings at the foot.
  // It folds to a rail of icons by button, Ctrl+B, or when the window is narrow.
  import { t } from "../lib/i18n.svelte";
  import { ctrl } from "../lib/keys";
  import { layout, SIDEBAR_MAX, SIDEBAR_MIN } from "../lib/layout.svelte";
  import { nav, type Screen } from "../lib/nav.svelte";
  import Brand from "./Brand.svelte";
  import Icon, { type IconName } from "./Icon.svelte";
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
    <Icon name={entry.icon} size={20} />
    {#if !layout.rail}<span>{t(entry.label)}</span>{/if}
  </button>
{/snippet}

<nav class="sidebar" class:rail={layout.rail} aria-label={t("Main")}>
  <div class="top">
    <span class="brand"><Brand wordmark={!layout.rail} size={30} /></span>
    {#if layout.windowWidth >= 1000}
      <button
        class="icon-button fold"
        title={layout.sidebarFolded ? t("Show the sidebar ({key})", { key: `${ctrl}+B` }) : t("Fold the sidebar ({key})", { key: `${ctrl}+B` })}
        aria-pressed={layout.sidebarFolded}
        onclick={() => layout.toggleSidebar()}><Icon name="sidebar" size={18} /></button
      >
    {/if}
  </div>
  {#each main as entry (entry.id)}
    {@render item(entry)}
  {/each}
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
    border-right: 1px solid var(--border);
  }

  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: var(--space-1) var(--space-1) var(--space-5) var(--space-3);
  }

  .rail .top {
    flex-direction: column;
    gap: var(--space-3);
    padding: var(--space-1) 0 var(--space-4);
  }

  .brand {
    display: flex;
  }

  .grow {
    flex: 1;
  }

  .nav-item {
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

  .nav-item.active {
    background: var(--surface-3);
    color: var(--text-primary);
    font-weight: var(--weight-bold);
  }
</style>
