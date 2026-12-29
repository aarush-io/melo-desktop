<script lang="ts" generics="T extends object">
  // Over a list of songs: finds in it, sorts it, and offers to play what that gave. The big
  // Play and Shuffle buttons above always mean the whole list.
  import { onMount, tick } from "svelte";
  import { t } from "../lib/i18n.svelte";
  import { ctrl } from "../lib/keys";
  import { menu, type MenuEntry } from "../lib/menu.svelte";
  import { offerFind, sortNames, type SongList, type SortBy } from "../lib/song-list.svelte";
  import Icon from "./Icon.svelte";

  let {
    list,
    label = t("Find in this playlist"),
    onsearch,
  }: {
    list: SongList<T>;
    label?: string;
    /** Looks for the words in all of the service's music, when they aren't here. */
    onsearch?: (query: string) => void;
  } = $props();

  let bar: HTMLElement | undefined = $state();
  let box: HTMLInputElement | undefined = $state();
  /** How far the page was scrolled before finding, to go back to. */
  let place: number | null = null;

  const finding = $derived(list.query.trim() !== "");
  const found = $derived(list.shown.length);
  const number = (n: number) => n.toLocaleString();

  function scroller(): HTMLElement | null {
    let at = bar?.parentElement ?? null;
    while (at && !/auto|scroll/.test(getComputedStyle(at).overflowY)) at = at.parentElement;
    return at;
  }

  onMount(() =>
    offerFind(() => {
      if (!finding) place = scroller()?.scrollTop ?? null;
      bar?.scrollIntoView({ block: "nearest" });
      box?.focus({ preventScroll: true });
      box?.select();
    }),
  );

  function oninput(e: Event & { currentTarget: HTMLInputElement }) {
    const next = e.currentTarget.value;
    if (!finding && next.trim()) place ??= scroller()?.scrollTop ?? null;
    if (next.trim() === "" && finding) void leave();
    else list.find(next);
  }

  async function leave() {
    list.find("");
    await tick();
    const back = place;
    place = null;
    // Once the rows are back, so there is somewhere to scroll to.
    requestAnimationFrame(() => {
      if (back !== null) scroller()?.scrollTo({ top: back });
    });
  }

  function onfindkey(e: KeyboardEvent) {
    if (e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    if (finding || place !== null) void leave();
    box?.blur();
  }

  /** Which way a sort goes, in words. */
  function way(by: SortBy, down: boolean): string {
    if (by === "length") return down ? t("Longest first") : t("Shortest first");
    return down ? t("Z to A") : t("A to Z");
  }

  function sortMenu(e: MouseEvent) {
    const now = list.sort;
    const entries: MenuEntry[] = [
      { label: t("Playlist order"), icon: now ? undefined : "check", run: () => list.order(null) },
      ...(Object.keys(sortNames) as SortBy[]).map((by) => ({
        label: now?.by === by ? `${sortNames[by]()} · ${way(by, now.down)}` : sortNames[by](),
        icon: now?.by === by ? ("check" as const) : undefined,
        run: () => list.order(by),
      })),
    ];
    menu.show(e, entries);
  }
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === "Escape" && !e.defaultPrevented && list.waiting && list.loading) {
      e.preventDefault();
      list.order(null);
    }
  }}
/>

<div class="over" bind:this={bar}>
  <div class="bar">
    <label class="find">
      <Icon name="search" size={16} />
      <input
        type="search"
        bind:this={box}
        value={list.query}
        {oninput}
        onkeydown={onfindkey}
        placeholder={label}
        aria-label={label}
        title={`${label} (${ctrl}+Shift+F)`}
        autocomplete="off"
        spellcheck="false"
      />
    </label>
    <button class="secondary" aria-haspopup="menu" onclick={sortMenu}>
      <Icon name="sliders" size={16} />
      {list.sort ? `${sortNames[list.sort.by]()} · ${way(list.sort.by, list.sort.down)}` : t("Sort")}
    </button>
  </div>

  {#if list.error && !list.loading}
    <p class="strip" role="alert">
      <span
        >{t("{have} of {total} songs loaded.", { have: number(list.items.length), total: number(list.total) })}
        {t("The connection was lost.")}</span
      >
      <button class="secondary" onclick={() => list.load()}>{t("Try again")}</button>
    </p>
  {/if}
  {#if list.waiting && !list.error}
    <p class="strip">
      <span role="status">{t("Loading the rest to sort it")}</span>
      <progress max={list.total} value={list.items.length} aria-label={t("Songs loaded")}></progress>
      <span class="far">{t("{have} of {total}", { have: number(list.items.length), total: number(list.total) })}</span>
      <button class="secondary" onclick={() => list.order(null)}>{t("Cancel")}</button>
    </p>
  {/if}
  {#if finding}
    <p class="strip">
      <span role="status">
        {#if found === 0 && list.done}
          {t("No songs match “{query}” here.", { query: list.query.trim() })}
        {:else if list.done || list.error}
          {found === 1 ? t("1 song found") : t("{count} songs found", { count: number(found) })}
        {:else}
          {t("{count} found so far, {have} of {total} songs searched", {
            count: number(found),
            have: number(list.items.length),
            total: number(list.total),
          })}
        {/if}
      </span>
      {#if found > 0}
        <button class="secondary" onclick={() => list.playShown(false)}><Icon name="play" size={16} /> {t("Play these")}</button>
        <button class="secondary" onclick={() => list.playShown(true)}
          ><Icon name="shuffle" size={16} /> {t("Shuffle these")}</button
        >
      {:else if list.done && onsearch}
        <button class="secondary" onclick={() => onsearch?.(list.query.trim())}>{t("Search all music")}</button>
      {/if}
    </p>
  {:else if list.sort && list.done && found > 0}
    <p class="strip">
      <button class="secondary" onclick={() => list.playShown(false)}
        ><Icon name="play" size={16} /> {t("Play in this order")}</button
      >
    </p>
  {/if}
</div>

<style>
  .over {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .bar,
  .strip {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2) var(--space-3);
    margin: 0;
  }

  .find {
    position: relative;
    display: flex;
    align-items: center;
    flex: 0 1 320px;
    color: var(--text-secondary);
  }

  .find > :global(svg) {
    position: absolute;
    left: var(--space-3);
    pointer-events: none;
  }

  .find input {
    width: 100%;
    padding-left: calc(var(--space-3) * 2 + 16px);
  }

  .strip {
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .far {
    font-variant-numeric: tabular-nums;
  }

  progress {
    flex: 0 1 180px;
    height: 6px;
    accent-color: var(--accent);
  }
</style>
