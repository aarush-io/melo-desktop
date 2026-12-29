<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { notes } from "../lib/notes.svelte";
  import { ctrl } from "../lib/keys";
</script>

{#each notes.list as note (note.id)}
  <div
    class={note.error ? "error-box" : "notice-box"}
    role={note.error ? "alert" : "status"}
    onpointerenter={() => notes.hold(note.id)}
    onpointerleave={() => notes.start(note.id)}
    onfocusin={() => notes.hold(note.id)}
    onfocusout={() => notes.start(note.id)}
  >
    <span class="grow">{note.text}</span>
    {#if note.open}
      <button
        class="secondary"
        onclick={() => {
          note.open?.();
          notes.close(note.id);
        }}>{t("Open")}</button
      >
    {/if}
    {#if note.action}
      <button
        class="secondary"
        title={note.action.undo ? `${note.action.label} (${ctrl}+Z)` : undefined}
        onclick={() => notes.act(note.id)}>{note.action.label}</button
      >
    {/if}
    <button class="text-button" onclick={() => notes.close(note.id)}>{t("Dismiss")}</button>
  </div>
{/each}
