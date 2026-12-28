<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { miniPlayer, player } from "../lib/api";
  import { duration } from "../lib/format";
  import { playerStore } from "../lib/player.svelte";
  import type { Panel, Repeat, Track } from "../lib/types";
  import Cover from "./Cover.svelte";
  import { songFallback } from "../lib/cover-fallback";
  import PlayPause from "./PlayPause.svelte";
  import { fly } from "svelte/transition";
  import { timing } from "../lib/motion";
  import Heart from "./Heart.svelte";
  import Icon from "./Icon.svelte";
  import { likeable, likes } from "../lib/likes.svelte";
  import { menu, type MenuEntry } from "../lib/menu.svelte";
  import { playlists } from "../lib/playlists.svelte";
  import SleepTimerMenu from "./SleepTimerMenu.svelte";

  let {
    panel,
    onpanel,
    onexpand,
    stage = false,
  }: {
    panel: Panel | null;
    /** The full-screen view is open: the cover button closes it. */
    stage?: boolean;
    /** Opens a side panel, or closes it if it is the one open. */
    onpanel: (panel: Panel) => void;
    /** Opens the full-screen view of the song playing, or closes it. */
    onexpand: () => void;
  } = $props();

  const s = $derived(playerStore.state);
  const track = $derived(s.track);
  const length = $derived(track?.duration_ms ?? 0);
  const playing = $derived(s.status === "playing");

  // A new song slides in from the side it came from: from the right on Next, the left on
  // Previous.
  let lastIndex: number | null = null;
  let dir = $state(0);
  $effect.pre(() => {
    const i = s.queue_index;
    if (lastIndex != null && i != null && i !== lastIndex) dir = i > lastIndex ? 1 : -1;
    lastIndex = i;
  });
  const slide = () => ({ x: dir * 16, opacity: 0, ...timing("gentle") });

  let seekValue = $state(0);
  $effect(() => {
    if (!playerStore.seeking) seekValue = s.position_ms;
  });

  let committing = false;

  function startSeek() {
    playerStore.seeking = true;
    window.addEventListener("pointerup", releaseSoon, { once: true });
    window.addEventListener("pointercancel", releaseSoon, { once: true });
  }

  /** How far one press of an arrow key moves, and Page Up or Page Down. */
  const KEY_STEP_MS = 5_000;
  const PAGE_STEP_MS = 30_000;

  // Arrow keys move by whole seconds, from where the last press left the bar, so quick
  // presses add up even before the player has caught up.
  function keySeek(e: KeyboardEvent) {
    const steps: Record<string, number> = {
      ArrowRight: KEY_STEP_MS,
      ArrowUp: KEY_STEP_MS,
      ArrowLeft: -KEY_STEP_MS,
      ArrowDown: -KEY_STEP_MS,
      PageUp: PAGE_STEP_MS,
      PageDown: -PAGE_STEP_MS,
    };
    const by = steps[e.key];
    if (by === undefined || !length) return;
    e.preventDefault();
    clearTimeout(keyRelease);
    playerStore.seeking = true;
    seekValue = Math.min(Math.max(seekValue + by, 0), length);
    void player.seek(seekValue);
    playerStore.state.position_ms = seekValue;
  }

  // Hold the bar a moment after the last key, until the player reports the new place.
  let keyRelease: ReturnType<typeof setTimeout> | undefined;
  function releaseAfterKeys() {
    clearTimeout(keyRelease);
    keyRelease = setTimeout(() => {
      if (!committing) playerStore.seeking = false;
    }, 600);
  }

  // A click or key that leaves the bar where it was changes nothing, so no change event
  // follows: let go of the bar anyway, or the time would stop following the song.
  function releaseSoon() {
    setTimeout(() => {
      if (!committing) playerStore.seeking = false;
    }, 0);
  }

  async function finishSeek() {
    committing = true;
    try {
      await player.seek(seekValue);
      playerStore.state.position_ms = seekValue;
    } finally {
      committing = false;
      playerStore.seeking = false;
    }
  }

  let volume = $state(1);
  let lastVolume = 1;
  $effect(() => {
    volume = s.volume;
  });

  function toggleMute() {
    if (volume > 0) {
      lastVolume = volume;
      void player.setVolume(0, true);
    } else {
      void player.setVolume(lastVolume || 1, true);
    }
  }

  function entries(track: Track): MenuEntry[] {
    const song = likeable(track);
    return [
      { label: stage ? t("Close full screen (Esc)") : t("Show the song full screen"), icon: stage ? "collapse" : "expand", run: onexpand },
      likes.entry(song),
      playlists.entry(song),
    ];
  }

  const nextRepeat: Record<Repeat, Repeat> = { off: "all", all: "one", one: "off" };
  const repeatLabel: Record<Repeat, string> = {
    off: "Repeat is off",
    all: "Repeating the queue",
    one: "Repeating this song",
  };
</script>

<footer class="player" aria-label={t("Player")}>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="now" oncontextmenu={(e) => track && menu.show(e, entries(track))}>
    {#if track}
      <button
        class="art"
        class:open={stage}
        style:view-transition-name={stage ? null : "now-cover"}
        title={stage ? t("Close full screen (Esc)") : t("Show the song full screen")}
        aria-pressed={stage}
        onclick={onexpand}
      >
        {#key track.id}
          <span class="art-in" in:fly={slide()}><Cover art={track.art} url={track.art_url} fallback={songFallback(track)} size={52} label={track.album ?? ""} /></span>
        {/key}
        <span class="art-expand"><Icon name={stage ? "collapse" : "expand"} size={18} /></span>
      </button>
      {#key track.id}
        <div class="meta" in:fly={slide()}>
          <span class="title" title={track.title}>{track.title}</span>
          <span class="artist" title={track.artist}>{track.artist}</span>
          {#if track.quality}<span class="quality" title={track.quality}>{track.quality}</span>{/if}
        </div>
      {/key}
      <span class="like"><Heart song={likeable(track)} title={track.title} keys="F" /></span>
    {:else}
      <span class="muted">{t("Nothing playing")}</span>
    {/if}
  </div>

  <div class="centre">
    <div class="buttons">
      <button
        class="icon small"
        class:on={s.shuffle}
        aria-pressed={s.shuffle}
        title={s.shuffle ? t("Shuffle is on") : t("Shuffle is off")}
        onclick={() => player.setShuffle(!s.shuffle)}><Icon name="shuffle" size={18} /></button
      >
      <button class="icon" title={t("Previous")} disabled={!track} onclick={() => player.previous()}
        ><Icon name="previous" /></button
      >
      <button
        class="play"
        title={s.loading ? t("Getting the song from YouTube Music") : playing ? t("Pause") : t("Play")}
        disabled={s.queue_len === 0}
        onclick={() => player.toggle()}
        >{#if s.loading}<span class="spinner loading" aria-label={t("Loading")}></span>{:else}<PlayPause
            {playing}
          />{/if}</button
      >
      <button class="icon" title={t("Next")} disabled={!track} onclick={() => player.next()}
        ><Icon name="next" /></button
      >
      <button
        class="icon small repeat"
        class:on={s.repeat !== "off"}
        aria-label={t(repeatLabel[s.repeat])}
        title={t(repeatLabel[s.repeat])}
        onclick={() => player.setRepeat(nextRepeat[s.repeat])}
        ><Icon name="repeat" size={18} />{#if s.repeat === "one"}<span class="one">1</span>{/if}</button
      >
    </div>
    <div class="seek">
      <span class="time">{duration(length ? Math.min(seekValue, length) : seekValue)}</span>
      <input
        type="range"
        min="0"
        max={Math.max(length, 1)}
        step="250"
        bind:value={seekValue}
        disabled={!track}
        aria-label={t("Position")}
        style:--fill="{length ? (seekValue / length) * 100 : 0}%"
        onpointerdown={startSeek}
        onkeydown={keySeek}
        onkeyup={releaseAfterKeys}
        onblur={releaseSoon}
        onchange={finishSeek}
      />
      <span class="time">{duration(length)}</span>
    </div>
  </div>

  <div class="side">
    <button class="icon small" title={volume > 0 ? t("Mute") : t("Unmute")} onclick={toggleMute}
      ><Icon name={volume > 0 ? "volume" : "muted"} size={18} /></button
    >
    <input
      class="volume"
      type="range"
      min="0"
      max="1"
      step="0.01"
      bind:value={volume}
      aria-label={t("Volume")}
      style:--fill="{volume * 100}%"
      oninput={() => player.setVolume(volume, false)}
      onchange={() => player.setVolume(volume, true)}
    />
    <SleepTimerMenu />
    <button class="icon small" title={t("Mini-player")} onclick={() => miniPlayer(true)}
      ><Icon name="mini" size={18} /></button
    >
    <button
      class="icon small"
      class:on={panel === "lyrics"}
      aria-pressed={panel === "lyrics"}
      title={t("Lyrics")}
      onclick={() => onpanel("lyrics")}><Icon name="lyrics" size={18} /></button
    >
    <button
      class="icon small"
      class:on={panel === "queue"}
      aria-pressed={panel === "queue"}
      title={t("Queue")}
      onclick={() => onpanel("queue")}><Icon name="queue" size={18} /></button
    >
  </div>
</footer>

<style>
  .quality {
    color: var(--accent);
    font-size: var(--text-xs);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .player {
    grid-area: player;
    display: grid;
    grid-template-columns: minmax(180px, 1fr) minmax(320px, 2fr) minmax(180px, 1fr);
    align-items: center;
    gap: var(--space-5);
    padding: 0 var(--space-5);
    background: var(--surface-1);
    border-top: var(--border-width) solid var(--border);
  }

  .now {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    min-width: 0;
  }

  .art {
    position: relative;
    flex: none;
    padding: 0;
    border-radius: var(--radius-sm);
  }

  .art-expand {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    border-radius: var(--radius-sm);
    background: var(--art-scrim);
    color: var(--on-art);
    opacity: 0;
    transition: opacity var(--duration-fast) var(--ease-standard);
  }

  .art:hover .art-expand,
  .art:focus-visible .art-expand,
  .art.open .art-expand {
    opacity: 1;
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

  .artist,
  .muted {
    color: var(--text-muted);
    font-size: var(--text-sm);
  }

  .like {
    flex: none;
    color: var(--text-secondary);
  }

  .like:has(:global([aria-pressed="true"])) {
    color: var(--text-primary);
  }

  .centre {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .buttons {
    display: flex;
    justify-content: center;
    align-items: center;
    gap: var(--space-3);
  }

  button {
    border: none;
    background: transparent;
    color: var(--text-secondary);
    cursor: pointer;
    display: grid;
    place-items: center;
    border-radius: var(--radius-pill);
  }

  button:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .icon {
    width: 34px;
    height: 34px;
  }

  .icon.small {
    width: 30px;
    height: 30px;
  }

  .icon:not(:disabled):hover {
    color: var(--text-primary);
    background: var(--surface-2);
  }

  .icon.on {
    color: var(--accent);
  }

  .repeat {
    position: relative;
  }

  .one {
    position: absolute;
    right: 3px;
    bottom: 2px;
    font-size: 9px;
    font-weight: var(--weight-bold);
  }

  .art-in {
    display: block;
  }

  .play {
    width: 40px;
    height: 40px;
    background: var(--text-primary);
    color: var(--surface-1);
    transition: transform var(--duration-fast) var(--ease-standard);
  }

  .play:not(:disabled):hover {
    transform: scale(1.06);
  }

  .seek {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .time {
    font-size: var(--text-xs);
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
    min-width: 40px;
    text-align: center;
  }

  .side {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: var(--space-2);
  }

  input[type="range"] {
    flex: 1;
    appearance: none;
    height: var(--bar-height);
    border-radius: var(--radius-pill);
    background: linear-gradient(to right, var(--bar-fill) var(--fill), var(--surface-3) var(--fill));
    /* A style can cut the bar into dots. */
    -webkit-mask: var(--bar-mask);
    mask: var(--bar-mask);
    cursor: pointer;
  }

  /* The bar itself is the track here, so the shared track and fill are switched off. */
  input[type="range"]::-webkit-slider-runnable-track {
    height: var(--bar-height);
    background: transparent;
  }

  input[type="range"]::-moz-range-track,
  input[type="range"]::-moz-range-progress {
    background: transparent;
  }

  input[type="range"]:hover:not(:disabled) {
    background: linear-gradient(to right, var(--bar-fill-hover) var(--fill), var(--surface-3) var(--fill));
  }

  input[type="range"]::-webkit-slider-thumb {
    appearance: none;
    width: var(--bar-thumb);
    height: var(--bar-thumb);
    margin-top: calc((var(--bar-height) - var(--bar-thumb)) / 2);
    border-radius: var(--radius-round);
    background: var(--text-primary);
    box-shadow: none;
    opacity: 0;
  }

  input[type="range"]:hover::-webkit-slider-thumb,
  input[type="range"]:focus-visible::-webkit-slider-thumb {
    opacity: 1;
  }

  input[type="range"]::-moz-range-thumb {
    width: var(--bar-thumb);
    height: var(--bar-thumb);
    border: none;
    border-radius: var(--radius-round);
    background: var(--text-primary);
  }

  .volume {
    flex: 0 1 110px;
  }
  .loading {
    width: 20px;
    height: 20px;
    border-color: color-mix(in srgb, var(--surface-1) 30%, transparent);
    border-top-color: var(--surface-1);
  }
</style>
