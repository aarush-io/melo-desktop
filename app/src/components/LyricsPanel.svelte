<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";
  import LyricsView from "./LyricsView.svelte";
  import LyricsOptions from "./LyricsOptions.svelte";
  import PanelTabs from "./PanelTabs.svelte";
  import { panelColours } from "../lib/lyric-vars.svelte";
  import type { LyricsColours, LyricsLook, Panel } from "../lib/types";

  let {
    onclose,
    onexpand,
    onpick,
    look,
    onlook,
    colours,
  }: {
    onclose: () => void;
    onexpand: () => void;
    onpick: (panel: Panel) => void;
    /** How the lyrics look in the panel, and its change. */
    look: LyricsLook;
    onlook: (look: LyricsLook) => void;
    colours: LyricsColours;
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
  <div class="panel-body" style={panelColours(colours)}>
    <LyricsView size="panel" {look} {onlook} />
  </div>
</aside>
