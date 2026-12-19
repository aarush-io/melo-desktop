<script lang="ts" module>
  import { pages } from "../../lib/youtube.svelte";
  import type { YouTubeBrowse } from "../../lib/types";

  /** The parts of a signed-in YouTube Music library, each a tab on the Library screen. */
  export const libraryParts: { label: string; page: YouTubeBrowse }[] = [
    { label: "Playlists", page: pages.playlists },
    { label: "Liked songs", page: pages.likedSongs },
    { label: "Albums", page: pages.albums },
    { label: "Artists", page: pages.artists },
    { label: "Songs", page: pages.songs },
    { label: "History", page: pages.history },
  ];
</script>

<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import Icon from "../Icon.svelte";
  import LoadPage from "./LoadPage.svelte";
  import { youtubeSignIn } from "../../lib/api";
  import { youtube } from "../../lib/youtube.svelte";

  /** Which part of the library to show; the Library screen's tabs pick it. */
  let { part = 0 }: { part?: number } = $props();
  let error = $state<string | null>(null);

  async function signIn() {
    error = null;
    try {
      await youtubeSignIn();
    } catch (e) {
      error = t("Could not open the sign-in window: {error}", { error: String(e) });
    }
  }
</script>

{#if youtube.session.signed_in}
  {#key part}
    <LoadPage browse={(libraryParts[part] ?? libraryParts[0]!).page} />
  {/key}
{:else}
  <div class="signed-out">
    <Icon name="user" size={40} />
    <h2>{t("Your YouTube Music library")}</h2>
    <p>
      {t("Sign in with your Google account to see your playlists, liked songs, albums and artists here, and to get your own picks on Home.")}
    </p>
    <button class="primary" onclick={signIn}>{t("Sign in to YouTube Music")}</button>
    {#if error}<p class="error-box" role="alert">{error}</p>{/if}
  </div>
{/if}

<style>
  .signed-out {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-3);
    margin: var(--space-7) auto;
    max-width: 440px;
    text-align: center;
    color: var(--text-secondary);
  }

  .signed-out h2 {
    color: var(--text-primary);
    font-size: var(--text-xl);
  }

  .signed-out p {
    margin: 0;
  }
</style>
