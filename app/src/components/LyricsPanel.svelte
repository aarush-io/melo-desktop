<script lang="ts">
  import Icon from "./Icon.svelte";
  import LyricsView from "./LyricsView.svelte";

  let { onclose, onexpand }: { onclose: () => void; onexpand: () => void } = $props();
</script>

<aside class="side-panel" aria-label="Lyrics">
  <header>
    <h2>Lyrics</h2>
    <span class="grow"></span>
    <button class="icon-button" title="Full screen" onclick={onexpand}><Icon name="expand" size={18} /></button>
    <button class="icon-button" title="Close" onclick={onclose}><Icon name="close" size={18} /></button>
  </header>
  <div class="panel-body">
    <LyricsView size="panel" />
  </div>
</aside>
