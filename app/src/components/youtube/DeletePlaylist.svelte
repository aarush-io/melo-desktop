<script lang="ts">
  // Asks before a playlist is deleted: it can't be brought back.
  import { t } from "../../lib/i18n.svelte";
  import { playlists } from "../../lib/playlists.svelte";

  let dialog: HTMLDialogElement | undefined = $state();
  let busy = $state(false);
  let error = $state<string | null>(null);
  const list = $derived(playlists.deleting);

  $effect(() => {
    if (list) {
      busy = false;
      error = null;
      dialog?.showModal();
    } else dialog?.close();
  });

  async function destroy() {
    if (!list || busy) return;
    busy = true;
    error = await playlists.destroy(list);
    busy = false;
    if (!error) playlists.deleting = null;
  }
</script>

<dialog
  bind:this={dialog}
  role="alertdialog"
  aria-labelledby="delete-title"
  aria-describedby="delete-why"
  onclose={() => (playlists.deleting = null)}
  onkeydown={(e) => e.stopPropagation()}
>
  <h2 id="delete-title">{t("Delete {playlist}?", { playlist: list?.title ?? "" })}</h2>
  <p id="delete-why">
    {t("It is deleted from YouTube Music, on every device. This can't be undone. The songs stay on YouTube Music.")}
  </p>
  {#if error}<p class="error-box" role="alert">{t("It wasn't deleted.")} {error}</p>{/if}
  <div class="acts">
    <!-- svelte-ignore a11y_autofocus -->
    <button class="secondary" autofocus onclick={() => (playlists.deleting = null)}>{t("Keep it")}</button>
    <button class="primary danger" disabled={busy} onclick={destroy}>{t("Delete playlist")}</button>
  </div>
</dialog>

<style>
  dialog {
    width: min(440px, calc(100% - 2 * var(--space-5)));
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

  h2 {
    margin: 0 0 var(--space-2);
    font-family: var(--font-display);
    font-size: var(--text-lg);
    overflow-wrap: anywhere;
  }

  p {
    margin: 0 0 var(--space-3);
    color: var(--text-secondary);
  }

  .acts {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: var(--space-2);
    margin-top: var(--space-4);
  }

  .danger,
  .danger:hover:not(:disabled) {
    background: var(--danger-strong);
    color: var(--on-danger);
  }
</style>
