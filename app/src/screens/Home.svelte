<script lang="ts">
  import LoadPage from "../components/youtube/LoadPage.svelte";
  import { pages, youtube } from "../lib/youtube.svelte";
</script>

<section class="home">
  <header>
    <h1>Home</h1>
    <button class="secondary" onclick={() => youtube.open(pages.moods)}>Moods & genres</button>
  </header>
  {#if !youtube.session.signed_in}
    <p class="quiet">
      These are YouTube Music's picks for everyone. Sign in from Settings to see your own.
    </p>
  {/if}
  <LoadPage browse={pages.home} />
</section>

<style>
  .home {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  header {
    display: flex;
    align-items: center;
    gap: var(--space-4);
  }

  h1 {
    flex: 1;
    font-size: var(--text-2xl);
  }

  p {
    margin: 0;
  }
</style>
