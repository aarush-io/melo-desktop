<script lang="ts" module>
  /** The parts of a signed-in Spotify library, each a tab on the Library screen. */
  export const spotifyParts = [{ label: "Liked songs" }, { label: "Playlists" }] as const;
</script>

<script lang="ts">
  import { untrack } from "svelte";
  import { t } from "../../lib/i18n.svelte";
  import { searchFor } from "../../lib/search.svelte";
  import Icon from "../Icon.svelte";
  import { pinEntry, spotifyPin } from "../../lib/pins.svelte";
  import MediaTile from "../MediaTile.svelte";
  import SignInForm from "./SpotifySignInForm.svelte";
  import ListBar from "../ListBar.svelte";
  import SpotifySongs from "./SpotifySongs.svelte";
  import { spotify, spotifyLikedList } from "../../lib/spotify.svelte";

  /** Which part of the library to show; the Library screen's tabs pick it. */
  let { part = 0 }: { part?: number } = $props();

  $effect(() => {
    if (!spotify.session.signed_in) return;
    if (part === 0) void spotify.loadLiked();
    else void spotify.loadPlaylists();
  });

  const liked = $derived(spotify.liked ?? []);
  let list = $state.raw(untrack(() => spotifyLikedList(liked)));
  $effect.pre(() => {
    const songs = liked;
    list = untrack(() => spotifyLikedList(songs));
  });
</script>

{#if !spotify.session.signed_in}
  <div class="empty-state">
    <Icon name="user" size={40} />
    <h2>{t("Your Spotify library")}</h2>
    <p>
      {t("Sign in with the email on your Spotify account to play your liked songs and playlists in Melo. Each song plays from its match on YouTube Music.")}
    </p>
    <SignInForm />
  </div>
{:else if part === 0}
  {#if spotify.liked == null}
    <p class="quiet" role="status"><span class="spinner"></span> {t("Loading your liked songs…")}</p>
  {:else if liked.length === 0}
    <p class="quiet">{t("No liked songs on Spotify yet.")}</p>
  {:else}
    <div class="detail-actions top">
      <button class="primary" onclick={() => list.playAll("play")}
        ><Icon name="play" size={18} /> {t("Play")}</button
      >
      <button class="secondary" onclick={() => list.playAll("shuffle")}
        ><Icon name="shuffle" size={18} /> {t("Shuffle")}</button
      >
      <button class="secondary" onclick={() => spotify.loadLiked(true)} disabled={spotify.loading}
        ><Icon name="refresh" size={18} /> {t("Refresh")}</button
      >
      <span class="quiet count">{t("{count} songs", { count: liked.length })}</span>
    </div>
    <ListBar {list} label={t("Find in your liked songs")} onsearch={(q) => searchFor(q, "spotify")} />
    <SpotifySongs {list} />
  {/if}
{:else if spotify.playlists == null}
  <p class="quiet" role="status"><span class="spinner"></span> {t("Loading your playlists…")}</p>
{:else if spotify.playlists.length === 0}
  <p class="quiet">{t("No playlists on Spotify yet.")}</p>
{:else}
  <div class="tile-grid">
    {#each spotify.playlists as playlist (playlist.uri)}
      <MediaTile
        title={playlist.name}
        subtitle={playlist.owner ?? (playlist.length ? t("{count} songs", { count: playlist.length }) : null)}
        url={playlist.cover}
        onopen={() => spotify.openPlaylist(playlist, "library")}
        onplay={() => spotify.playPlaylist(playlist)}
        menu={() => [
          { label: t("Play"), icon: "play", run: () => void spotify.playPlaylist(playlist) },
          { label: t("Open"), icon: "forward", run: () => void spotify.openPlaylist(playlist, "library") },
          pinEntry(spotifyPin(playlist)),
        ]}
      />
    {/each}
  </div>
{/if}

<style>
  .top {
    align-items: center;
    margin: 0 0 var(--space-2);
  }

  .count {
    margin-left: var(--space-2);
  }
</style>
