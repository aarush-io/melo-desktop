<script lang="ts">
  // The play and pause icon as one shape that morphs: the two bars of pause fold into the
  // two halves of the play triangle. Under Motion Off it simply switches.
  let { playing, size = 22 }: { playing: boolean; size?: number } = $props();
</script>

<svg class="pp" class:playing width={size} height={size} viewBox="0 0 24 24" aria-hidden="true">
  <path class="left" />
  <path class="right" />
</svg>

<style>
  .pp path {
    fill: currentColor;
    transition: d var(--spring-snappy-ms) var(--spring-snappy);
  }

  /* Play: a triangle in two halves, each a four-point shape so it can turn into a bar. */
  .left {
    d: path("M7 4 L12.5 7.6 L12.5 16.4 L7 20 Z");
  }

  .right {
    d: path("M12.5 7.6 L19.5 12 L19.5 12 L12.5 16.4 Z");
  }

  /* Pause: two bars with the same four points. */
  .playing .left {
    d: path("M6 5 L10 5 L10 19 L6 19 Z");
  }

  .playing .right {
    d: path("M14 5 L18 5 L18 19 L14 19 Z");
  }
</style>
