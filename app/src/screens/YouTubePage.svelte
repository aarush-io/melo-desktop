<script lang="ts">
  import Icon from "../components/Icon.svelte";
  import LoadPage from "../components/youtube/LoadPage.svelte";
  import { youtube } from "../lib/youtube.svelte";
  import type { YouTubeBrowse } from "../lib/types";

  let { browse, backLabel }: { browse: YouTubeBrowse; backLabel: string } = $props();
</script>

<section class="youtube-page screen-stack">
  <button class="back-button" onclick={() => youtube.back()}
    ><Icon name="back" size={18} /> {backLabel}</button
  >
  {#key `${browse.browse_id}:${browse.params ?? ""}:${youtube.pages.length}`}
    <LoadPage {browse} />
  {/key}
</section>
