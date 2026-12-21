<script lang="ts">
  // Melo's own title bar, across the whole window: the mark over the sidebar, then the
  // sidebar button, Back and Forward, the search field and the mini-player; at the right
  // commands, history, the account, a menu of the rest, and the window buttons. Empty
  // parts of the bar move the window; a double click maximizes it.
  import { t } from "../lib/i18n.svelte";
  import { ctrl } from "../lib/keys";
  import { layout } from "../lib/layout.svelte";
  import { miniPlayer } from "../lib/api";
  import { menu, type MenuEntry } from "../lib/menu.svelte";
  import { nav } from "../lib/nav.svelte";
  import { appWindow, isMac, ownControls } from "../lib/window.svelte";
  import { pages, youtube } from "../lib/youtube.svelte";
  import Brand from "./Brand.svelte";
  import Icon from "./Icon.svelte";
  import SearchBox from "./SearchBox.svelte";

  let { searchFocus, onpalette }: { searchFocus: number; onpalette: () => void } = $props();

  const account = $derived(youtube.session.account);
  const initial = $derived((account?.name ?? "").trim().charAt(0).toUpperCase());

  function more(e: MouseEvent) {
    const entries: MenuEntry[] = [
      { label: t("Commands ({key})", { key: `${ctrl}+K` }), icon: "command", run: onpalette },
      { label: t("Mini-player"), icon: "mini", run: () => void miniPlayer(true) },
      {
        label: layout.sidebarFolded ? t("Show the sidebar ({key})", { key: `${ctrl}+B` }) : t("Fold the sidebar ({key})", { key: `${ctrl}+B` }),
        icon: "sidebar",
        run: () => layout.toggleSidebar(),
      },
    ];
    if (youtube.session.signed_in) {
      entries.push({ label: t("Listening history"), icon: "history", divider: true, run: () => youtube.open(pages.history) });
    }
    entries.push(
      { label: t("Together"), icon: "users", divider: !youtube.session.signed_in, run: () => nav.go("together") },
      { label: t("Settings"), icon: "settings", run: () => nav.go("settings") },
    );
    menu.show(e, entries);
  }
</script>

<header class="title-bar" class:mac={isMac} data-tauri-drag-region>
  <div class="mark" data-tauri-drag-region>
    {#if !(isMac && layout.rail)}
      <span class="brand"><Brand wordmark={!layout.rail} size={26} /></span>
    {/if}
  </div>

  <div class="tools">
    <button
      class="icon"
      title={layout.sidebarFolded ? t("Show the sidebar ({key})", { key: `${ctrl}+B` }) : t("Fold the sidebar ({key})", { key: `${ctrl}+B` })}
      aria-label={t("Sidebar")}
      aria-pressed={!layout.rail}
      disabled={layout.windowWidth < 1000}
      onclick={() => layout.toggleSidebar()}><Icon name="sidebar" size={18} /></button
    >
    <button
      class="icon"
      title={t("Back ({key})", { key: "Alt+Left" })}
      aria-label={t("Back")}
      disabled={!nav.canGoBack}
      onclick={() => nav.back()}><Icon name="back" size={18} /></button
    >
    <button
      class="icon"
      title={t("Forward ({key})", { key: "Alt+Right" })}
      aria-label={t("Forward")}
      disabled={!nav.canGoForward}
      onclick={() => nav.forward()}><Icon name="forward" size={18} /></button
    >
    <SearchBox focus={searchFocus} />
    <button class="icon" title={t("Mini-player")} aria-label={t("Mini-player")} onclick={() => void miniPlayer(true)}
      ><Icon name="mini" size={18} /></button
    >

    <span class="grow" data-tauri-drag-region></span>

    <button class="icon" title={t("Commands ({key})", { key: `${ctrl}+K` })} aria-label={t("Commands")} onclick={onpalette}
      ><Icon name="command" size={18} /></button
    >
    {#if youtube.session.signed_in}
      <button
        class="icon"
        title={t("Listening history")}
        aria-label={t("Listening history")}
        onclick={() => youtube.open(pages.history)}><Icon name="history" size={18} /></button
      >
    {/if}
    <button
      class="account"
      title={account ? t("Signed in as {name}", { name: account.name }) : t("Accounts and settings")}
      aria-label={t("Accounts and settings")}
      onclick={() => nav.go("settings")}
    >
      {#if account?.photo}
        <img src={account.photo} alt="" referrerpolicy="no-referrer" />
      {:else if initial}
        {initial}
      {:else}
        <Icon name="user" size={16} />
      {/if}
    </button>
    <button class="icon" title={t("More")} aria-label={t("More")} aria-haspopup="menu" onclick={more}
      ><Icon name="more" size={18} /></button
    >
  </div>

  {#if ownControls}
    <div class="window">
      <button title={t("Minimize")} aria-label={t("Minimize")} onclick={() => appWindow.minimize()}
        ><Icon name="minimize" size={16} /></button
      >
      <button
        title={appWindow.maximized ? t("Restore") : t("Maximize")}
        aria-label={appWindow.maximized ? t("Restore") : t("Maximize")}
        onclick={() => appWindow.toggleMaximize()}
        ><Icon name={appWindow.maximized ? "restore" : "maximize"} size={16} /></button
      >
      <button class="close" title={t("Close")} aria-label={t("Close")} onclick={() => appWindow.close()}
        ><Icon name="close" size={16} /></button
      >
    </div>
  {/if}
</header>

<style>
  .title-bar {
    grid-area: titlebar;
    position: relative;
    z-index: 30;
    display: flex;
    align-items: stretch;
    height: var(--titlebar-height);
    background: var(--surface-1);
    border-bottom: var(--border-width) solid var(--border);
    user-select: none;
  }

  /* Lines up with the sidebar under it. */
  .mark {
    display: flex;
    align-items: center;
    flex: none;
    width: var(--sidebar-now);
    padding-left: var(--space-5);
    border-right: var(--border-width) solid var(--border);
  }

  /* Room for the traffic lights. */
  .mac .mark {
    padding-left: 84px;
  }

  .brand {
    display: flex;
    pointer-events: none;
  }

  .tools {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    flex: 1;
    min-width: 0;
    padding: 0 var(--space-3);
  }

  .grow {
    flex: 1;
    align-self: stretch;
    min-width: var(--space-4);
  }

  .icon,
  .account {
    display: grid;
    place-items: center;
    flex: none;
    width: 34px;
    height: 34px;
    padding: 0;
    border: none;
    border-radius: var(--radius-round);
    background: transparent;
    color: var(--text-secondary);
    cursor: pointer;
  }

  .icon:hover:not(:disabled) {
    background: var(--surface-2);
    color: var(--text-primary);
  }

  .icon:disabled {
    opacity: 0.35;
    cursor: default;
  }

  .account {
    width: 30px;
    height: 30px;
    margin: 0 var(--space-1);
    overflow: hidden;
    background: color-mix(in srgb, var(--brand-deep) 30%, var(--surface-2));
    color: var(--text-primary);
    font-size: var(--text-sm);
    font-weight: var(--weight-bold);
  }

  .account img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .tools :global(.box) {
    height: 34px;
    margin: 0 var(--space-2);
    background: var(--surface-2);
  }

  .window {
    display: flex;
    flex: none;
  }

  .window button {
    display: grid;
    place-items: center;
    width: 46px;
    height: 100%;
    padding: 0;
    border: none;
    border-radius: 0;
    background: transparent;
    color: var(--text-secondary);
    cursor: pointer;
  }

  .window button:hover {
    background: var(--surface-3);
    color: var(--text-primary);
  }

  .window .close:hover {
    background: var(--close-hover);
    color: var(--on-close);
  }
</style>
