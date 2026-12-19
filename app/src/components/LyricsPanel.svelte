<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";
  import LyricsView from "./LyricsView.svelte";

  let { onclose, onexpand }: { onclose: () => void; onexpand: () => void } = $props();
</script>

<aside class="side-panel" aria-label={t("Lyrics")}>
  <header>
    <h2>{t("Lyrics")}</h2>
    <span class="grow"></span>
    <button class="icon-button" title={t("Full screen")} onclick={onexpand}><Icon name="expand" size={18} /></button>
    <button class="icon-button" title={t("Close")} onclick={onclose}><Icon name="close" size={18} /></button>
  </header>
  <div class="panel-body">
    <LyricsView size="panel" />
  </div>
</aside>
