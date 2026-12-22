<script lang="ts">
  // "Wrong lyrics?": every set of lyrics found for the song, with how well each fits, to
  // pick one and keep it. Also a search under other names, and an .lrc file from disk.
  import { t } from "../lib/i18n.svelte";
  import { duration } from "../lib/format";
  import { lyricsStore } from "../lib/lyrics.svelte";
  import { shape } from "../lib/lyrics-shape";
  import { playerStore } from "../lib/player.svelte";
  import type { LyricsCandidate } from "../lib/types";
  import Icon from "./Icon.svelte";

  const track = $derived(playerStore.state.track);
  let title = $state("");
  let artist = $state("");
  let found = $state<LyricsCandidate[]>([]);
  let searching = $state(false);
  let error = $state<string | null>(null);
  let preview = $state<string | null>(null);
  let file: HTMLInputElement | undefined = $state();
  let ticket = 0;

  // Opening looks under the song's own names.
  $effect(() => {
    if (!lyricsStore.picking || !track) return;
    title = track.title;
    artist = track.artist;
    void search(true);
  });

  async function search(own = false) {
    const mine = ++ticket;
    searching = true;
    error = null;
    try {
      const list = await lyricsStore.candidates(own ? undefined : title, own ? undefined : artist);
      if (mine === ticket) {
        found = list;
        preview = list[0]?.id ?? null;
      }
    } catch (e) {
      if (mine === ticket) error = t("Could not search for lyrics: {error}", { error: String(e) });
    } finally {
      if (mine === ticket) searching = false;
    }
  }

  function close() {
    lyricsStore.picking = false;
    found = [];
    error = null;
  }

  async function pick(c: LyricsCandidate) {
    await lyricsStore.choose(c.lyrics);
    close();
  }

  async function fromFile(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const chosen = input.files?.[0];
    input.value = "";
    if (!chosen) return;
    try {
      await lyricsStore.chooseFile(chosen);
      close();
    } catch (err) {
      error = String(err instanceof Error ? err.message : err);
    }
  }

  async function automatic() {
    await lyricsStore.automatic();
    close();
  }

  /** "Same length", "4 s longer", or nothing when the source doesn't say. */
  function fit(c: LyricsCandidate): string | null {
    if (!c.duration_ms || !track?.duration_ms) return null;
    const off = Math.round((c.duration_ms - track.duration_ms) / 1000);
    if (Math.abs(off) <= 1) return t("Same length");
    return off > 0 ? t("{seconds} s longer", { seconds: off }) : t("{seconds} s shorter", { seconds: -off });
  }

  const source: Record<string, string> = { lrclib: "LRCLIB", you_tube_music: "YouTube Music", netease: "NetEase Cloud Music", file: t("This song's file") };
  const shown = $derived(found.find((c) => c.id === preview) ?? null);
  const previewLines = $derived(
    shown
      ? shown.lyrics.synced.length > 0
        ? shape(shown.lyrics.synced).lines.map((l) => [l.text, l.background && `(${l.background})`].filter(Boolean).join(" "))
        : (shown.lyrics.plain ?? "").split("\n")
      : [],
  );

  // Before the song view sees it, so Escape closes this window and not the view too.
  function onkeydown(e: KeyboardEvent) {
    if (lyricsStore.picking && e.key === "Escape") {
      e.preventDefault();
      close();
    }
  }
</script>

<svelte:window onkeydowncapture={onkeydown} />

{#if lyricsStore.picking && track}
  <div class="scrim" role="presentation" onpointerdown={(e) => e.target === e.currentTarget && close()}>
    <div class="dialog" role="dialog" aria-modal="true" aria-label={t("Pick the lyrics")}>
      <header>
        <div class="titles">
          <h2>{t("Pick the lyrics")}</h2>
          <p>{track.title} · {track.artist} · {duration(track.duration_ms)}</p>
        </div>
        <button class="close" title={t("Close")} onclick={close}><Icon name="close" size={18} /></button>
      </header>

      <form
        class="search"
        onsubmit={(e) => {
          e.preventDefault();
          void search();
        }}
      >
        <input type="text" class="field" bind:value={title} placeholder={t("Song")} aria-label={t("Song")} />
        <input type="text" class="field" bind:value={artist} placeholder={t("Artist")} aria-label={t("Artist")} />
        <button class="secondary" type="submit" disabled={searching || !title.trim()}>{t("Search")}</button>
      </form>

      <div class="body">
        <ul class="list" aria-busy={searching}>
          {#if searching}
            <li class="quiet"><span class="spinner" aria-label={t("Loading")}></span> {t("Looking for lyrics")}</li>
          {:else if error}
            <li class="quiet">{error}</li>
          {:else if found.length === 0}
            <li class="quiet">{t("Nothing found under these names. Try other spellings, or load a file.")}</li>
          {/if}
          {#if !searching}
            {#each found as c (c.id)}
              {@const how = fit(c)}
              <li>
                <button
                  class="candidate"
                  class:selected={preview === c.id}
                  onclick={() => (preview = c.id)}
                  ondblclick={() => void pick(c)}
                >
                  <span class="name">{c.title || track.title}</span>
                  <span class="by">{[c.artist, c.album].filter(Boolean).join(" · ")}</span>
                  <span class="tags">
                    <span class="tag" class:timed={c.lyrics.synced.length > 0}
                      >{c.lyrics.synced.length > 0 ? t("Timed") : c.lyrics.instrumental ? t("Instrumental") : t("Words only")}</span
                    >
                    {#if how}<span class="tag" class:off={how !== t("Same length")}>{how}</span>{/if}
                    <span class="from">{source[c.lyrics.source] ?? c.lyrics.source}</span>
                  </span>
                </button>
              </li>
            {/each}
          {/if}
        </ul>
        <div class="preview" aria-label={t("Preview")}>
          {#if shown}
            <ol>
              {#each previewLines.slice(0, 40) as line, i (i)}<li>{line}</li>{/each}
            </ol>
          {/if}
        </div>
      </div>

      <footer>
        <button class="text-button" onclick={() => file?.click()}><Icon name="folder" size={16} /> {t("Load an .lrc file")}</button>
        <input bind:this={file} type="file" accept=".lrc,.txt,text/plain" hidden onchange={fromFile} />
        <button class="text-button" onclick={automatic}><Icon name="refresh" size={16} /> {t("Let Melo choose again")}</button>
        <span class="grow"></span>
        <button class="primary" disabled={!shown} onclick={() => shown && void pick(shown)}>{t("Use these lyrics")}</button>
      </footer>
    </div>
  </div>
{/if}

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 250;
    display: grid;
    place-items: center;
    padding: var(--space-6);
    background: var(--scrim);
    animation: fade var(--duration-normal) var(--ease-standard);
  }

  .dialog {
    display: flex;
    flex-direction: column;
    width: min(860px, 100%);
    height: min(620px, 100%);
    overflow: hidden;
    border: var(--border-width) solid var(--border);
    border-radius: var(--radius-lg);
    /* Solid, not blurred: see `.stage.covered` in NowPlaying. */
    background: var(--surface-solid);
    box-shadow: var(--shadow-dialog), var(--rim);
    color: var(--text-primary);
    animation: pop var(--duration-slow) var(--ease-emphasized);
  }

  header {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-4) var(--space-5) var(--space-3);
  }

  .titles {
    flex: 1;
    min-width: 0;
  }

  h2 {
    margin: 0;
    font-family: var(--font-display);
    font-size: var(--text-lg);
  }

  .titles p {
    margin: 2px 0 0;
    color: var(--text-muted);
    font-size: var(--text-sm);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .close {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border: none;
    border-radius: var(--radius-pill);
    background: transparent;
    color: var(--text-secondary);
    cursor: pointer;
  }

  .close:hover {
    background: var(--surface-3);
    color: var(--text-primary);
  }

  .search {
    display: flex;
    gap: var(--space-2);
    padding: 0 var(--space-5) var(--space-3);
    border-bottom: var(--border-width) solid var(--border);
  }

  .search .field {
    flex: 1;
    min-width: 0;
  }

  .body {
    display: grid;
    grid-template-columns: minmax(0, 1.1fr) minmax(0, 1fr);
    flex: 1;
    min-height: 0;
  }

  .list {
    margin: 0;
    padding: var(--space-2);
    list-style: none;
    overflow-y: auto;
    border-right: var(--border-width) solid var(--border);
  }

  .quiet {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-3);
    color: var(--text-muted);
    font-size: var(--text-sm);
  }

  .candidate {
    display: grid;
    gap: 2px;
    width: 100%;
    padding: var(--space-2) var(--space-3);
    border: var(--border-width) solid transparent;
    border-radius: var(--radius-md);
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .candidate:hover {
    background: var(--surface-2);
  }

  .candidate.selected {
    border-color: var(--accent);
    background: var(--surface-2);
  }

  .name {
    font-weight: var(--weight-medium);
  }

  .by {
    color: var(--text-muted);
    font-size: var(--text-sm);
  }

  .tags {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1);
    margin-top: 2px;
  }

  .tag {
    padding: 0 var(--space-2);
    border-radius: var(--radius-pill);
    background: var(--surface-3);
    color: var(--text-secondary);
    font-size: var(--text-xs);
    line-height: 1.7;
  }

  .tag.timed {
    background: color-mix(in srgb, var(--accent) 22%, transparent);
    color: var(--text-primary);
  }

  .tag.off {
    color: var(--text-muted);
  }

  .from {
    margin-left: auto;
    color: var(--text-muted);
    font-size: var(--text-xs);
  }

  .preview {
    overflow-y: auto;
    padding: var(--space-3) var(--space-5);
    mask-image: linear-gradient(#000 85%, transparent);
  }

  .preview ol {
    margin: 0;
    padding: 0;
    list-style: none;
    display: grid;
    gap: var(--space-1);
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  footer {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--space-3);
    padding: var(--space-3) var(--space-5);
    border-top: var(--border-width) solid var(--border);
  }

  footer .text-button {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
  }

  .grow {
    flex: 1;
  }

  @keyframes fade {
    from {
      opacity: 0;
    }
  }

  @keyframes pop {
    from {
      opacity: 0;
      transform: scale(0.97);
    }
  }

  :global(:root[data-motion="off"]) .scrim,
  :global(:root[data-motion="off"]) .dialog {
    animation: none;
  }

  @media (max-width: 640px) {
    .body {
      grid-template-columns: minmax(0, 1fr);
    }

    .preview {
      display: none;
    }
  }
</style>
