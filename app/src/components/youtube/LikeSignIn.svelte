<script lang="ts">
  // The heart was clicked while signed out: offers to sign in, and then saves that like.
  import { t } from "../../lib/i18n.svelte";
  import { likes } from "../../lib/likes.svelte";

  let first: HTMLButtonElement | undefined = $state();
  let before: HTMLElement | null = null;

  $effect(() => {
    if (!likes.asking) return;
    before = document.activeElement as HTMLElement | null;
    first?.focus();
  });

  function close() {
    likes.asking = null;
    before?.focus?.();
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    close();
  }
</script>

{#if likes.asking}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div class="offer" role="dialog" aria-labelledby="like-offer" aria-describedby="like-offer-why" tabindex="-1" {onkeydown}>
    <strong id="like-offer">{likes.then ? t("Put songs in your playlists") : t("Keep the songs you like")}</strong>
    <p id="like-offer-why">
      {likes.then
        ? t("Sign in to YouTube Music and pick a playlist for “{title}”.", { title: likes.asking.title })
        : t("Sign in to YouTube Music and Melo saves “{title}” to your Liked songs.", { title: likes.asking.title })}
    </p>
    <div class="acts">
      <button class="primary" bind:this={first} onclick={() => likes.signIn()}>{t("Sign in")}</button>
      <button class="secondary" onclick={close}>{t("Not now")}</button>
    </div>
  </div>
{/if}

<style>
  .offer {
    position: fixed;
    left: var(--space-5);
    bottom: calc(var(--player-height) + var(--space-3));
    z-index: 230;
    width: min(340px, calc(100vw - 2 * var(--space-5)));
    padding: var(--space-4);
    border: var(--border-width) solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--surface-solid);
    color: var(--text-primary);
    box-shadow: var(--shadow-dialog), var(--rim);
    animation: rise var(--duration-normal) var(--ease-emphasized);
  }

  p {
    margin: var(--space-1) 0 var(--space-3);
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .acts {
    display: flex;
    gap: var(--space-2);
  }

  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }
</style>
