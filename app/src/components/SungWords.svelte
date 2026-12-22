<script lang="ts">
  // A line's words, each filling as it is sung (styles/ui.css, .ly-word).
  import { createClock } from "../lib/clock";
  import { startLoop } from "../lib/loop";
  import { sungPart, type TimedWord } from "../lib/lyrics-shape";
  import { motionLevel } from "../lib/motion";
  import { playerStore } from "../lib/player.svelte";

  let { words }: { words: TimedWord[] } = $props();

  const position = $derived(playerStore.state.position_ms);
  const playing = $derived(playerStore.state.status === "playing");
  const clock = createClock();
  $effect(() => clock.sync(position, playing));

  let box: HTMLElement | undefined = $state();
  $effect(() => {
    if (!box || words.length === 0) return;
    // Paused, a seek is the only thing that moves the fill; playing, the loop does.
    if (!playing) void position;
    const spans = [...box.querySelectorAll<HTMLElement>(".ly-word")];
    const paint = () => {
      const now = clock.now();
      const whole = motionLevel() !== "full";
      words.forEach((w, i) => {
        spans[i]?.style.setProperty("--ly-p", (whole ? Number(now >= w.from) : sungPart(w, now)).toFixed(3));
      });
    };
    paint();
    if (!playing) return;
    return startLoop(() => {
      paint();
      return true;
    });
  });
</script>

<span bind:this={box}>{#each words as w, i (i)}<span class="ly-word">{w.text}</span>{/each}</span>
