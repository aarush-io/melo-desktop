<script lang="ts">
  // The songs of a Spotify list, long or short.
  import SongRows from "../SongRows.svelte";
  import SpotifySongRow from "./SpotifySongRow.svelte";
  import type { SongList } from "../../lib/song-list.svelte";
  import type { SpotifySong } from "../../lib/types";

  let { list }: { list: SongList<SpotifySong> } = $props();
</script>

<SongRows items={list.shown} {list}>
  {#snippet row(song, i)}
    <SpotifySongRow {song} onplay={() => list.playFrom(i)} />
  {/snippet}
</SongRows>
