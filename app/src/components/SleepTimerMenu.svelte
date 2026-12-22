<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { player } from "../lib/api";
  import { playerStore } from "../lib/player.svelte";
  import Icon from "./Icon.svelte";

  const timer = $derived(playerStore.state.sleep_timer);
  let open = $state(false);
  let now = $state(Date.now());

  // Keeps the minutes left fresh while a timer runs.
  $effect(() => {
    if (!timer) return;
    const tick = setInterval(() => (now = Date.now()), 15_000);
    return () => clearInterval(tick);
  });

  const left = $derived.by(() => {
    if (timer?.kind !== "at") return null;
    return Math.max(1, Math.ceil((timer.ends_at_ms - now) / 60_000));
  });

  const title = $derived(
    timer?.kind === "end_of_track"
      ? t("Sleep timer: stops after this song")
      : left !== null
        ? t("Sleep timer: {count} min left", { count: left })
        : t("Sleep timer"),
  );

  const choices = [15, 30, 45, 60, 90];

  function pick(minutes: number | null, endOfTrack = false) {
    open = false;
    void player.sleep(minutes, endOfTrack);
  }

  function onwindowclick(e: MouseEvent) {
    if (open && !(e.target as HTMLElement).closest(".sleep")) open = false;
  }

  function onkeydown(e: KeyboardEvent) {
    if (open && e.key === "Escape") open = false;
  }
</script>

<svelte:window onclick={onwindowclick} {onkeydown} />

<div class="sleep">
  <button
    class="icon-button"
    class:on={timer !== null}
    aria-haspopup="menu"
    aria-expanded={open}
    {title}
    onclick={() => {
      now = Date.now();
      open = !open;
    }}
    ><Icon name="moon" size={18} />{#if left !== null}<span class="badge">{left}</span>{/if}</button
  >
  {#if open}
    <div class="menu" role="menu">
      <div class="menu-label">{t("Stop the music")}</div>
      {#each choices as m (m)}
        <button role="menuitem" onclick={() => pick(m)}>{t("In {count} minutes", { count: m })}</button>
      {/each}
      <button
        role="menuitem"
        class:selected={timer?.kind === "end_of_track"}
        onclick={() => pick(null, true)}>{t("After this song")}</button
      >
      {#if timer}
        <hr />
        <button role="menuitem" onclick={() => pick(null)}>{t("Turn off the timer")}</button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .sleep {
    position: relative;
  }

  .sleep > button {
    position: relative;
  }

  .badge {
    position: absolute;
    right: -2px;
    bottom: -2px;
    min-width: 16px;
    padding: 0 3px;
    border-radius: var(--radius-pill);
    background: var(--selected-bg);
    color: var(--on-selected);
    font-size: 9px;
    font-weight: var(--weight-bold);
    line-height: 14px;
  }

  .menu {
    right: 0;
    bottom: calc(100% + var(--space-2));
  }
</style>
