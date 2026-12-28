<script lang="ts">
  // The search field in the top bar. Typing opens the Search screen; suggestions drop
  // down under the field and the arrow keys pick one.
  import { t } from "../lib/i18n.svelte";
  import { ctrl } from "../lib/keys";
  import { nav } from "../lib/nav.svelte";
  import { searchStore as s } from "../lib/search.svelte";
  import Icon from "./Icon.svelte";

  /** Bumped by the app to put the cursor in the field. */
  let { focus = 0 }: { focus?: number } = $props();

  let input: HTMLInputElement | undefined = $state();
  $effect(() => {
    if (focus === 0) return;
    input?.focus();
    input?.select();
  });

  /** The suggestion picked with the arrow keys, or -1 for what was typed. */
  let picked = $state(-1);
  let suggestTimer: ReturnType<typeof setTimeout> | undefined;

  function showSearch() {
    if (nav.screen !== "search") nav.go("search");
  }

  function oninput() {
    picked = -1;
    showSearch();
    clearTimeout(suggestTimer);
    suggestTimer = setTimeout(() => void s.suggest(s.query), 150);
  }

  function submit(e: SubmitEvent) {
    e.preventDefault();
    clearTimeout(suggestTimer);
    const query = picked >= 0 ? (s.suggestions[picked] ?? s.query) : s.query;
    picked = -1;
    s.clearSuggestions();
    showSearch();
    void s.search(query);
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      if (s.suggestions.length === 0) input?.blur();
      s.clearSuggestions();
      picked = -1;
      return;
    }
    if (s.suggestions.length === 0) return;
    if (e.key === "ArrowDown") {
      e.preventDefault();
      picked = Math.min(s.suggestions.length - 1, picked + 1);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      picked = Math.max(-1, picked - 1);
    }
  }

  function choose(suggestion: string) {
    clearTimeout(suggestTimer);
    s.clearSuggestions();
    picked = -1;
    showSearch();
    void s.search(suggestion);
  }
</script>

<form class="box" onsubmit={submit} role="search">
  <Icon name="search" size={18} />
  <input
    bind:this={input}
    bind:value={s.query}
    {oninput}
    {onkeydown}
    onblur={() => setTimeout(() => s.clearSuggestions(), 150)}
    type="search"
    placeholder={t("Search songs, albums, artists and playlists")}
    aria-label={t("Search")}
    aria-autocomplete="list"
    autocomplete="off"
    spellcheck="false"
  />
  {#if s.searching}
    <span class="spinner" aria-label={t("Searching")}></span>
  {:else}
    <kbd>{ctrl} F</kbd>
  {/if}
  {#if s.suggestions.length > 0}
    <ul class="suggestions" role="listbox" aria-label={t("Suggestions")}>
      {#each s.suggestions as suggestion, i (suggestion)}
        <li role="option" aria-selected={picked === i}>
          <button
            type="button"
            class:picked={picked === i}
            onmousedown={(e) => e.preventDefault()}
            onclick={() => choose(suggestion)}
            ><Icon name="search" size={16} /> {suggestion}</button
          >
        </li>
      {/each}
    </ul>
  {/if}
</form>

<style>
  .box {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    flex: 0 1 520px;
    min-width: 200px;
    height: 40px;
    padding: 0 var(--space-3) 0 var(--space-4);
    border-radius: var(--radius-pill);
    /* Mostly solid, so the hint stays readable over a bright cover behind Glass. */
    background: color-mix(in srgb, var(--surface-solid) 88%, transparent);
    color: var(--text-secondary);
    border: var(--border-width) solid var(--search-border);
  }

  .box:focus-within {
    border-color: var(--text-secondary);
  }

  /* The box around it is the field; the input inside draws nothing of its own, whatever the
     shared text-field look does on hover and focus. */
  .box input,
  .box input:hover,
  .box input:focus {
    flex: 1;
    min-width: 0;
    height: auto;
    padding: 0;
    border: none;
    border-radius: 0;
    outline: none;
    box-shadow: none;
    background: transparent;
    color: var(--text-primary);
    font-size: var(--text-sm);
  }

  .box input::-webkit-search-cancel-button {
    display: none;
  }

  kbd {
    font-family: inherit;
    font-size: var(--text-xs);
    padding: 1px 6px;
    border: var(--border-width) solid var(--border);
    border-radius: var(--radius-sm);
    white-space: nowrap;
  }

  .suggestions {
    position: absolute;
    top: calc(100% + 6px);
    left: 0;
    right: 0;
    z-index: 30;
    margin: 0;
    padding: var(--space-1);
    list-style: none;
    border-radius: var(--radius-md);
    border: var(--border-width) solid var(--border);
    background: var(--float-bg);
    backdrop-filter: var(--float-blur);
    box-shadow: var(--shadow-1), var(--rim);
  }

  .suggestions button {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    width: 100%;
    padding: var(--space-2) var(--space-3);
    border: none;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text-primary);
    text-align: left;
    cursor: pointer;
  }

  .suggestions button:hover,
  .suggestions button.picked {
    background: var(--surface-2);
  }
</style>
