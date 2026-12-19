<script lang="ts">
  import { fromEvent, label } from "../../lib/keys";

  let {
    value,
    disabled = false,
    onchange,
  }: { value: string; disabled?: boolean; onchange: (keys: string) => void } = $props();

  let recording = $state(false);

  function onkeydown(e: KeyboardEvent) {
    if (!recording) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape") {
      recording = false;
      return;
    }
    const keys = fromEvent(e);
    if (keys === null) return;
    recording = false;
    onchange(keys);
  }
</script>

<button
  class="secondary hotkey"
  class:recording
  {disabled}
  title={recording ? "Press the keys, Esc to cancel, Backspace for none" : "Change"}
  onclick={() => (recording = !recording)}
  onblur={() => (recording = false)}
  {onkeydown}>{recording ? "Press the keys…" : label(value)}</button
>

<style>
  .hotkey {
    min-width: 170px;
    font-variant-numeric: tabular-nums;
  }

  .recording {
    outline: 2px solid var(--accent);
  }
</style>
