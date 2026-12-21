<script lang="ts">
  // The listener's pins in the sidebar: click to open, right-click for more, drag to put
  // them in order. In the rail only the covers show.
  import { player } from "../lib/api";
  import { t } from "../lib/i18n.svelte";
  import { layout } from "../lib/layout.svelte";
  import { menu, type MenuEntry } from "../lib/menu.svelte";
  import { pinKind, pinStore } from "../lib/pins.svelte";
  import { spotify } from "../lib/spotify.svelte";
  import { youtube } from "../lib/youtube.svelte";
  import type { Pin } from "../lib/types";
  import Cover from "./Cover.svelte";
  import { pageFallback } from "../lib/cover-fallback";

  let dragging = $state<string | null>(null);
  let over = $state<number | null>(null);

  function playable(p: Pin): boolean {
    const item = p.item;
    return item.source !== "youtube" || item.play_playlist_id != null;
  }

  function play(p: Pin) {
    const item = p.item;
    if (item.source === "youtube") {
      if (item.play_playlist_id) void youtube.playPlaylist(item.play_playlist_id, "play");
    } else if (item.source === "spotify") {
      void spotify.playPlaylist(item.playlist);
    } else {
      player.playAlbum(item.album_id, 0).catch((e) => (pinStore.error = String(e)));
    }
  }

  function entries(p: Pin, i: number): MenuEntry[] {
    const list: MenuEntry[] = [{ label: t("Open"), icon: "forward", run: () => pinStore.open(p) }];
    if (playable(p)) list.push({ label: t("Play"), icon: "play", run: () => play(p) });
    if (i > 0) list.push({ label: t("Move up"), icon: "back", divider: true, run: () => void pinStore.move(p.key, i - 1) });
    if (i < pinStore.list.length - 1) {
      list.push({ label: t("Move down"), icon: "forward", divider: i === 0, run: () => void pinStore.move(p.key, i + 1) });
    }
    list.push({ label: t("Unpin"), icon: "pin", divider: true, run: () => void pinStore.toggle(p) });
    return list;
  }

  function drop(to: number) {
    const key = dragging;
    dragging = null;
    over = null;
    if (key == null) return;
    const from = pinStore.list.findIndex((p) => p.key === key);
    // Dropping on the lower half of a pin puts it after that pin.
    const target = from < to ? to - 1 : to;
    if (from !== -1 && target !== from) void pinStore.move(key, target);
  }
</script>

{#if pinStore.list.length > 0}
  <section class="pins" class:rail={layout.rail} aria-label={t("Pinned")}>
    {#if !layout.rail}<h2>{t("Pinned")}</h2>{/if}
    <ul>
      {#each pinStore.list as p, i (p.key)}
        <li
          class:dragging={dragging === p.key}
          class:drop-before={over === i}
          class:drop-after={over === pinStore.list.length && i === pinStore.list.length - 1}
        >
          <button
            class="pin"
            draggable="true"
            title={layout.rail ? p.item.title : undefined}
            onclick={() => pinStore.open(p)}
            oncontextmenu={(e) => menu.show(e, entries(p, i))}
            ondragstart={(e) => {
              dragging = p.key;
              e.dataTransfer?.setData("text/plain", p.item.title);
              if (e.dataTransfer) e.dataTransfer.effectAllowed = "move";
            }}
            ondragend={() => {
              dragging = null;
              over = null;
            }}
            ondragover={(e) => {
              if (dragging == null) return;
              e.preventDefault();
              const box = (e.currentTarget as HTMLElement).getBoundingClientRect();
              over = e.clientY > box.top + box.height / 2 ? i + 1 : i;
            }}
            ondrop={(e) => {
              e.preventDefault();
              drop(over ?? i);
            }}
          >
            <Cover
              art={p.item.source === "local" ? p.item.art : null}
              url={p.item.source === "local" ? null : p.item.art_url}
              fallback={p.item.source === "youtube" ? pageFallback(p.item.browse) : undefined}
              size={layout.rail ? 44 : 40}
              round={p.item.kind === "artist"}
              label={p.item.title}
            />
            {#if !layout.rail}
              <span class="text">
                <span class="name">{p.item.title}</span>
                <span class="kind">{pinKind(p.item)}</span>
              </span>
            {/if}
          </button>
        </li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  .pins {
    display: flex;
    flex-direction: column;
    min-height: 0;
    margin-top: var(--space-4);
    padding-top: var(--space-4);
    border-top: var(--border-width) solid var(--border);
  }

  h2 {
    margin: 0 0 var(--space-2);
    padding: 0 var(--space-4);
    color: var(--text-muted);
    font-size: var(--text-xs);
    font-weight: var(--weight-bold);
    letter-spacing: var(--label-tracking);
    text-transform: var(--label-case);
    font-family: var(--font-label);
  }

  ul {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
    overflow-y: auto;
  }

  li {
    position: relative;
  }

  li.dragging {
    opacity: 0.4;
  }

  li.drop-before::before,
  li.drop-after::after {
    content: "";
    position: absolute;
    left: var(--space-2);
    right: var(--space-2);
    height: 2px;
    border-radius: var(--radius-line);
    background: var(--text-primary);
  }

  li.drop-before::before {
    top: -2px;
  }

  li.drop-after::after {
    bottom: -2px;
  }

  .pin {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    width: 100%;
    padding: 6px var(--space-2);
    border: none;
    border-radius: var(--radius-md);
    background: transparent;
    color: inherit;
    text-align: left;
    cursor: pointer;
  }

  .rail .pin {
    justify-content: center;
    padding: 4px 0;
  }

  .pin:hover {
    background: var(--surface-2);
  }

  .pin :global(.cover) {
    flex: none;
  }

  .text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .name,
  .kind {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .name {
    font-weight: var(--weight-medium);
  }

  .kind {
    color: var(--text-muted);
    font-size: var(--text-sm);
  }
</style>
