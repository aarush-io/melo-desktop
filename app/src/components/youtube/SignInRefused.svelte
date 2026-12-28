<script lang="ts">
  // Shown when Google turns a sign-in away. Google's own page only says that the browser may not
  // be secure, which leaves people doubting their password.
  import { t } from "../../lib/i18n.svelte";
  import { youtubeSignIn } from "../../lib/api";
  import { youtube } from "../../lib/youtube.svelte";

  let dialog: HTMLDialogElement | undefined = $state();

  // showModal keeps the focus inside, and gives it back to where it was on closing.
  $effect(() => {
    if (youtube.refused) dialog?.showModal();
    else dialog?.close();
  });

  async function again() {
    youtube.refused = false;
    try {
      await youtubeSignIn();
    } catch (e) {
      youtube.error = t("Could not open the sign-in window: {error}", { error: String(e) });
    }
  }

  // Before the rest of Melo sees them, so Space doesn't also pause the music.
  function onkeydown(e: KeyboardEvent) {
    e.stopPropagation();
  }
</script>

<dialog
  bind:this={dialog}
  aria-labelledby="refused-title"
  aria-describedby="refused-why refused-still"
  onclose={() => (youtube.refused = false)}
  {onkeydown}
>
  <h2 id="refused-title">{t("Google turned this sign-in away")}</h2>
  <p id="refused-why">
    {t("Google sometimes refuses sign-in windows inside apps. This doesn't mean your password is wrong. Melo hasn't changed anything.")}
  </p>
  <p id="refused-still">{t("You can still search, play and download.")}</p>
  <div class="actions">
    <button class="secondary" onclick={() => (youtube.refused = false)}>{t("Carry on without an account")}</button>
    <!-- svelte-ignore a11y_autofocus -->
    <button class="primary" autofocus onclick={again}>{t("Try again")}</button>
  </div>
</dialog>

<style>
  dialog {
    width: min(460px, calc(100% - 2 * var(--space-5)));
    margin: auto;
    padding: var(--space-5);
    border: var(--border-width) solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--surface-solid);
    box-shadow: var(--shadow-dialog), var(--rim);
    color: var(--text-primary);
  }

  dialog::backdrop {
    background: var(--scrim);
  }

  dialog[open] {
    animation: pop var(--duration-slow) var(--ease-emphasized);
  }

  h2 {
    margin: 0 0 var(--space-3);
    font-family: var(--font-display);
    font-size: var(--text-lg);
  }

  p {
    margin: 0 0 var(--space-3);
    color: var(--text-secondary);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: var(--space-2);
    margin-top: var(--space-5);
  }

  @keyframes pop {
    from {
      opacity: 0;
      transform: translateY(8px) scale(0.98);
    }
  }
</style>
