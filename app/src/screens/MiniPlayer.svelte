<script lang="ts">
  import { t, setLanguage } from "../lib/i18n.svelte";
  // The mini-player window: the song playing and its controls, on top of other windows.
  import { onMount } from "svelte";
  import Cover from "../components/Cover.svelte";
  import { songFallback } from "../lib/cover-fallback";
  import Icon from "../components/Icon.svelte";
  import { getSettings, miniPlayer, player } from "../lib/api";
  import { playerStore } from "../lib/player.svelte";
  import { applyTheme } from "../lib/theme";

  const s = $derived(playerStore.state);
  const track = $derived(s.track);
  const playing = $derived(s.status === "playing");
  const fill = $derived(track?.duration_ms ? (s.position_ms / track.duration_ms) * 100 : 0);

  onMount(() => {
    getSettings()
      .then((settings) => {
        applyTheme(settings.theme);
        setLanguage(settings.language);
      })
      .catch(() => {});
    const disconnect = playerStore.connect();
    return () => void disconnect.then((d) => d());
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.code === "Space") {
      e.preventDefault();
      void player.toggle();
    } else if (e.key === "Escape") {
      void miniPlayer(false);
    }
  }
</script>

<svelte:window {onkeydown} />

<main class="mini" data-tauri-drag-region>
  <div class="art" data-tauri-drag-region>
    {#if track}
      <Cover art={track.art} url={track.art_url} fallback={songFallback(track)} size={72} label={track.album ?? ""} />
    {:else}
      <span class="empty"><Icon name="note" size={24} /></span>
    {/if}
  </div>
  <div class="body" data-tauri-drag-region>
    <div class="meta" data-tauri-drag-region>
      <span class="title" data-tauri-drag-region>{track?.title ?? t("Nothing playing")}</span>
      <span class="artist" data-tauri-drag-region>{track?.artist ?? ""}</span>
    </div>
    <div class="controls">
      <button class="icon" title={t("Previous")} disabled={!track} onclick={() => player.previous()}
        ><Icon name="previous" size={18} /></button
      >
      <button
        class="play"
        title={playing ? t("Pause") : t("Play")}
        disabled={s.queue_len === 0}
        onclick={() => player.toggle()}
        >{#if s.loading}<span class="spinner" aria-label={t("Loading")}></span>{:else}<Icon
            name={playing ? "pause" : "play"}
            size={18}
          />{/if}</button
      >
      <button class="icon" title={t("Next")} disabled={!track} onclick={() => player.next()}
        ><Icon name="next" size={18} /></button
      >
    </div>
    <div class="progress" role="progressbar" aria-valuenow={Math.round(fill)} aria-valuemin={0} aria-valuemax={100}>
      <span style:width="{fill}%"></span>
    </div>
  </div>
  <div class="window">
    <button class="icon small" title={t("Back to the full window (Esc)")} onclick={() => miniPlayer(false)}
      ><Icon name="expand" size={16} /></button
    >
  </div>
</main>

<style>
  :global(html),
  :global(body) {
    overflow: hidden;
  }

  .mini {
    user-select: none;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    height: 100vh;
    padding: var(--space-3);
    background: var(--surface-1);
    border: var(--border-width) solid var(--border);
    box-sizing: border-box;
  }

  .art :global(.cover),
  .empty {
    border-radius: var(--radius-md);
  }

  .empty {
    display: grid;
    place-items: center;
    width: 72px;
    height: 72px;
    background: var(--surface-3);
    color: var(--text-muted);
  }

  .body {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .meta {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .title,
  .artist {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .title {
    font-weight: var(--weight-medium);
  }

  .artist {
    color: var(--text-muted);
    font-size: var(--text-sm);
  }

  .controls {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  button {
    display: grid;
    place-items: center;
    border: none;
    border-radius: var(--radius-pill);
    background: transparent;
    color: var(--text-secondary);
    cursor: pointer;
  }

  button:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .icon {
    width: 30px;
    height: 30px;
  }

  .icon:not(:disabled):hover {
    color: var(--text-primary);
    background: var(--surface-2);
  }

  .play {
    width: 34px;
    height: 34px;
    background: var(--text-primary);
    color: var(--surface-1);
  }

  .progress {
    height: 3px;
    border-radius: var(--radius-pill);
    background: var(--surface-3);
    overflow: hidden;
  }

  .progress span {
    display: block;
    height: 100%;
    background: var(--selected-bg);
  }

  .window {
    align-self: flex-start;
  }
</style>
