<script lang="ts">
  import Icon from "../components/Icon.svelte";
  import Shelf from "../components/youtube/Shelf.svelte";
  import { searchStore as s, type SearchTab } from "../lib/search.svelte";

  /** Bumped by the app to put the cursor in the search box. */
  let { focus = 0 }: { focus?: number } = $props();

  let input: HTMLInputElement | undefined = $state();
  $effect(() => {
    void focus;
    input?.focus();
    input?.select();
  });

  const tabs: { id: SearchTab; label: string }[] = [
    { id: "all", label: "All" },
    { id: "songs", label: "Songs" },
    { id: "videos", label: "Videos" },
    { id: "albums", label: "Albums" },
    { id: "artists", label: "Artists" },
    { id: "playlists", label: "Playlists" },
  ];

  /** The suggestion picked with the arrow keys, or -1 for what was typed. */
  let picked = $state(-1);
  let suggestTimer: ReturnType<typeof setTimeout> | undefined;

  function oninput() {
    picked = -1;
    clearTimeout(suggestTimer);
    suggestTimer = setTimeout(() => void s.suggest(s.query), 150);
  }

  function submit(e: SubmitEvent) {
    e.preventDefault();
    clearTimeout(suggestTimer);
    const query = picked >= 0 ? (s.suggestions[picked] ?? s.query) : s.query;
    picked = -1;
    s.clearSuggestions();
    void s.search(query);
  }

  function onkeydown(e: KeyboardEvent) {
    if (s.suggestions.length === 0) return;
    if (e.key === "ArrowDown") {
      e.preventDefault();
      picked = Math.min(s.suggestions.length - 1, picked + 1);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      picked = Math.max(-1, picked - 1);
    } else if (e.key === "Escape") {
      s.clearSuggestions();
      picked = -1;
    }
  }

  function choose(suggestion: string) {
    clearTimeout(suggestTimer);
    s.clearSuggestions();
    picked = -1;
    void s.search(suggestion);
  }

  function pickTab(tab: SearchTab) {
    if (s.searched) void s.search(s.searched, tab);
    else s.tab = tab;
  }

  const empty = $derived(
    s.tab === "all" ? s.shelves.length === 0 : s.items.length === 0,
  );
</script>

<section class="search">
  <form class="box" onsubmit={submit} role="search">
    <Icon name="search" size={20} />
    <input
      bind:this={input}
      bind:value={s.query}
      {oninput}
      {onkeydown}
      onblur={() => setTimeout(() => s.clearSuggestions(), 150)}
      type="search"
      placeholder="Search songs, albums, artists and playlists"
      aria-label="Search YouTube Music"
      aria-autocomplete="list"
      autocomplete="off"
      spellcheck="false"
    />
    {#if s.searching}
      <span class="spinner" aria-label="Searching"></span>
    {/if}
    {#if s.suggestions.length > 0}
      <ul class="suggestions" role="listbox" aria-label="Suggestions">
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

  <div class="tab-strip" role="tablist">
    {#each tabs as t (t.id)}
      <button
        role="tab"
        aria-selected={s.tab === t.id}
        class:selected={s.tab === t.id}
        onclick={() => pickTab(t.id)}>{t.label}</button
      >
    {/each}
  </div>

  {#if s.error}
    <p class="error-box" role="alert">{s.error}</p>
  {/if}

  {#if !empty}
    <div class="results" class:dim={s.searching}>
      {#if s.tab === "all"}
        {#each s.shelves as shelf, i (i)}
          <Shelf {shelf} />
        {/each}
      {:else}
        <Shelf
          shelf={{
            title: null,
            strapline: null,
            style: "list",
            items: s.items,
            more: null,
            continuation: null,
          }}
        />
        {#if s.continuation}
          <button class="secondary more" onclick={() => s.more()} disabled={s.loadingMore}>
            {#if s.loadingMore}<span class="spinner"></span>{:else}<Icon name="plus" size={16} />{/if}
            Show more
          </button>
        {/if}
      {/if}
    </div>
  {:else if s.searched && !s.searching}
    <p class="quiet">Nothing found for “{s.searched}”.</p>
  {:else if !s.searching}
    <div class="empty">
      <Icon name="search" size={40} />
      <h2>Search YouTube Music</h2>
      <p>Songs play in Melo's own player, with no ads.</p>
    </div>
  {/if}
</section>

<style>
  .search {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .box {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: 0 var(--space-4);
    height: 48px;
    border-radius: var(--radius-pill);
    background: var(--surface-2);
    color: var(--text-muted);
    border: 1px solid var(--border);
  }

  .box:focus-within {
    border-color: var(--accent);
  }

  input {
    flex: 1;
    min-width: 0;
    border: none;
    outline: none;
    background: transparent;
    color: var(--text-primary);
    font: inherit;
    font-size: var(--text-md);
  }

  input::-webkit-search-cancel-button {
    display: none;
  }

  .suggestions {
    position: absolute;
    top: calc(100% + 6px);
    left: 0;
    right: 0;
    z-index: 5;
    margin: 0;
    padding: var(--space-1);
    list-style: none;
    border-radius: var(--radius-md);
    border: 1px solid var(--border);
    background: var(--surface-1);
    box-shadow: var(--shadow-1);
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

  .results {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
  }

  .dim {
    opacity: 0.6;
  }

  .more {
    align-self: flex-start;
  }

  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-7) 0;
    color: var(--text-muted);
    text-align: center;
  }

  .empty h2 {
    color: var(--text-primary);
    font-size: var(--text-lg);
  }

  .empty p {
    margin: 0;
  }
</style>
