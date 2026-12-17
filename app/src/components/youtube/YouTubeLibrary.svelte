<script lang="ts">
  import Icon from "../Icon.svelte";
  import LoadPage from "./LoadPage.svelte";
  import { youtubeSignIn } from "../../lib/api";
  import { pages, youtube } from "../../lib/youtube.svelte";
  import type { YouTubeBrowse } from "../../lib/types";

  const parts: { label: string; page: YouTubeBrowse }[] = [
    { label: "Playlists", page: pages.playlists },
    { label: "Liked songs", page: pages.likedSongs },
    { label: "Albums", page: pages.albums },
    { label: "Artists", page: pages.artists },
    { label: "Songs", page: pages.songs },
    { label: "History", page: pages.history },
  ];

  let part = $state(0);
  let error = $state<string | null>(null);

  async function signIn() {
    error = null;
    try {
      await youtubeSignIn();
    } catch (e) {
      error = `Could not open the sign-in window: ${String(e)}`;
    }
  }
</script>

{#if youtube.session.signed_in}
  <div class="part-strip" role="tablist">
    {#each parts as p, i (p.label)}
      <button role="tab" aria-selected={part === i} class:selected={part === i} onclick={() => (part = i)}
        >{p.label}</button
      >
    {/each}
  </div>
  {#key part}
    <LoadPage browse={(parts[part] ?? parts[0]!).page} />
  {/key}
{:else}
  <div class="signed-out">
    <Icon name="user" size={40} />
    <h2>Your YouTube Music library</h2>
    <p>
      Sign in with your Google account to see your playlists, liked songs, albums and artists
      here, and to get your own picks on Home.
    </p>
    <button class="primary" onclick={signIn}>Sign in to YouTube Music</button>
    {#if error}<p class="error-box" role="alert">{error}</p>{/if}
  </div>
{/if}

<style>
  .part-strip {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .part-strip button {
    padding: var(--space-1) var(--space-4);
    border: 1px solid var(--border);
    border-radius: var(--radius-pill);
    background: var(--surface-2);
    color: var(--text-primary);
    cursor: pointer;
  }

  .part-strip button.selected {
    background: var(--text-primary);
    color: var(--bg);
  }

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
