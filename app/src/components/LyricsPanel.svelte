<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";
  import LyricsView from "./LyricsView.svelte";
  import LyricsOptions from "./LyricsOptions.svelte";
  import PanelTabs from "./PanelTabs.svelte";
  import type { LyricsLook, Panel } from "../lib/types";

  let {
    onclose,
    onexpand,
    onpick,
    look,
    onlook,
  }: {
    onclose: () => void;
    onexpand: () => void;
    onpick: (panel: Panel) => void;
    /** How the lyrics look in the panel, and its change. */
    look: LyricsLook;
    onlook: (look: LyricsLook) => void;
  } = $props();
</script>

<aside class="side-panel" aria-label={t("Lyrics")}>
  <header>
    <PanelTabs panel="lyrics" {onpick} />
    <span class="grow"></span>
    <LyricsOptions {look} {onlook} />
    <button class="icon-button" title={t("Full screen")} onclick={onexpand}><Icon name="expand" size={18} /></button>
    <button class="icon-button" title={t("Close")} onclick={onclose}><Icon name="close" size={18} /></button>
  </header>
  <div class="panel-body">
    <LyricsView size="panel" {look} {onlook} />
  </div>
</aside>
