<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { likes, type Likeable } from "../lib/likes.svelte";
  import Icon from "./Icon.svelte";

  let {
    song,
    title,
    said = null,
    size = 18,
    keys = "",
    onclick = undefined,
  }: {
    /** null for a song that isn't from YouTube Music: the heart is dimmed and says why. */
    song: Likeable | null;
    title: string;
    /** What the song's own page said, until something newer is known. */
    said?: boolean | null;
    size?: number;
    /** The shortcut, shown in the tooltip. */
    keys?: string;
    /** Used in place of the plain change, as in the list of liked songs. */
    onclick?: () => void;
  } = $props();

  const liked = $derived(song !== null && likes.of(song.id, said));
  const why = $derived(likes.why(song));
  const tip = $derived(why ?? (liked ? t("Remove from Liked songs") : t("Like")) + (keys ? ` (${keys})` : ""));
  // One beat for a like made here, not for songs that come in liked.
  let beat = $state(false);

  function click() {
    if (!why && !liked) beat = true;
    if (onclick && !why) onclick();
    else likes.toggle(song, said);
  }
</script>

<button
  class="heart"
  class:liked
  class:beat={beat && liked}
  aria-label={why ? `${t("Like {title}", { title })}. ${why}` : t("Like {title}", { title })}
  aria-pressed={liked}
  aria-disabled={why !== null}
  title={tip}
  onclick={click}
  onanimationend={() => (beat = false)}><Icon name="heart" {size} full={liked} /></button
>

<style>
  .heart {
    flex: none;
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border: none;
    border-radius: var(--radius-pill);
    background: transparent;
    color: inherit;
    cursor: pointer;
  }

  .heart:hover {
    background: var(--surface-3);
  }

  .heart[aria-disabled="true"] {
    opacity: 0.4;
    cursor: default;
  }

  .beat {
    animation: beat var(--duration-slow) var(--ease-emphasized);
  }

  @keyframes beat {
    40% {
      transform: scale(1.22);
    }
  }
</style>
