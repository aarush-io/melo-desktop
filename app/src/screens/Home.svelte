<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import LoadPage from "../components/youtube/LoadPage.svelte";
  import { pages, youtube } from "../lib/youtube.svelte";
</script>

<section class="home screen-stack">
  <header class="screen-head">
    <h1>{t("Home")}</h1>
    <button class="secondary" onclick={() => youtube.open(pages.moods)}>Moods & genres</button>
  </header>
  {#if !youtube.session.signed_in}
    <p class="quiet">
      {t("These are YouTube Music's picks for everyone. Sign in from Settings to see your own.")}
    </p>
  {/if}
  <LoadPage browse={pages.home} />
</section>
