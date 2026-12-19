<script lang="ts">
  // The bar over every page: Back and Forward, the search field, listening history and
  // the account. It turns solid once the page scrolls under it.
  import { t } from "../lib/i18n.svelte";
  import { ctrl } from "../lib/keys";
  import { nav } from "../lib/nav.svelte";
  import { pages, youtube } from "../lib/youtube.svelte";
  import Icon from "./Icon.svelte";
  import SearchBox from "./SearchBox.svelte";

  let {
    scrolled,
    searchFocus,
    onpalette,
  }: { scrolled: boolean; searchFocus: number; onpalette: () => void } = $props();

  const account = $derived(youtube.session.account);
  const initial = $derived((account?.name ?? "").trim().charAt(0).toUpperCase());
</script>

<header class="top-bar" class:scrolled>
  <button
    class="round"
    title={t("Back ({key})", { key: "Alt+Left" })}
    aria-label={t("Back")}
    disabled={!nav.canGoBack}
    onclick={() => nav.back()}><Icon name="back" size={18} /></button
  >
  <button
    class="round"
    title={t("Forward ({key})", { key: "Alt+Right" })}
    aria-label={t("Forward")}
    disabled={!nav.canGoForward}
    onclick={() => nav.forward()}><Icon name="forward" size={18} /></button
  >
  <SearchBox focus={searchFocus} />
  <span class="grow"></span>
  <button class="round" title={t("Commands ({key})", { key: `${ctrl}+K` })} aria-label={t("Commands")} onclick={onpalette}
    ><Icon name="command" size={18} /></button
  >
  {#if youtube.session.signed_in}
    <button
      class="round"
      title={t("Listening history")}
      aria-label={t("Listening history")}
      onclick={() => youtube.open(pages.history)}><Icon name="history" size={18} /></button
    >
  {/if}
  <button
    class="round account"
    title={account ? t("Signed in as {name}", { name: account.name }) : t("Accounts and settings")}
    aria-label={t("Accounts and settings")}
    onclick={() => nav.go("settings")}
  >
    {#if account?.photo}
      <img src={account.photo} alt="" referrerpolicy="no-referrer" />
    {:else if initial}
      {initial}
    {:else}
      <Icon name="user" size={18} />
    {/if}
  </button>
</header>

<style>
  .top-bar {
    position: sticky;
    top: 0;
    z-index: 10;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    height: var(--topbar-height);
    margin: 0 calc(-1 * var(--page-gutter)) var(--space-4);
    padding: 0 var(--page-gutter);
    background: transparent;
    transition:
      background-color var(--duration-normal) var(--ease-standard),
      box-shadow var(--duration-normal) var(--ease-standard);
  }

  .top-bar.scrolled {
    background: var(--bg);
    box-shadow: 0 1px 0 var(--border);
  }

  .grow {
    flex: 1;
  }

  .round {
    display: grid;
    place-items: center;
    flex: none;
    width: 36px;
    height: 36px;
    padding: 0;
    border: none;
    border-radius: 50%;
    background: var(--surface-1);
    color: var(--text-primary);
    cursor: pointer;
    overflow: hidden;
  }

  .round:hover:not(:disabled) {
    background: var(--surface-3);
  }

  .round:disabled {
    color: var(--text-muted);
    opacity: 0.5;
    cursor: default;
  }

  .account {
    width: 36px;
    font-weight: var(--weight-bold);
    background: color-mix(in srgb, var(--brand-deep) 30%, var(--surface-2));
  }

  .account img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .top-bar :global(form) {
    margin-left: var(--space-2);
  }
</style>
