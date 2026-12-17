<script lang="ts" module>
  // Simple 24×24 line icons drawn for Melo.
  const paths = {
    play: "M8 5.5v13l11-6.5z",
    pause: "M7 5h4v14H7zM13 5h4v14h-4z",
    next: "M6 6l9 6-9 6zM16 6h2v12h-2z",
    previous: "M18 6l-9 6 9 6zM6 6h2v12H6z",
    shuffle:
      "M4 7h3.5c2 0 3.2 1 4.5 3l1.5 2.5c1.2 2 2.4 3 4.5 3H20M4 17h3.5c2 0 3-.8 4-2.3M14 9.3c1-1.5 2-2.3 4-2.3h2M17.5 4.5 20 7l-2.5 2.5M17.5 13 20 15.5 17.5 18",
    repeat: "M5 11V9a2 2 0 0 1 2-2h11M15.5 4.5 18 7l-2.5 2.5M19 13v2a2 2 0 0 1-2 2H6M8.5 19.5 6 17l2.5-2.5",
    volume: "M4 9.5h3.5L12 6v12l-4.5-3.5H4zM15.5 9a4 4 0 0 1 0 6M18 6.5a7.5 7.5 0 0 1 0 11",
    muted: "M4 9.5h3.5L12 6v12l-4.5-3.5H4zM16 9.5l5 5M21 9.5l-5 5",
    queue: "M4 6h12M4 11h12M4 16h7M17 14v6M14 17h6",
    close: "M6 6l12 12M18 6 6 18",
    plus: "M12 5v14M5 12h14",
    playNext: "M4 6h10M4 11h10M4 16h6M15 13l5 3-5 3z",
    folder: "M3.5 6.5a1.5 1.5 0 0 1 1.5-1.5h4l2 2h8a1.5 1.5 0 0 1 1.5 1.5v9a1.5 1.5 0 0 1-1.5 1.5H5A1.5 1.5 0 0 1 3.5 17.5z",
    refresh: "M19 12a7 7 0 1 1-2.05-4.95M19 4.5V8h-3.5",
    back: "M15 5l-7 7 7 7",
    search: "M10.5 17a6.5 6.5 0 1 0 0-13 6.5 6.5 0 0 0 0 13zM15.5 15.5 20 20",
    radio: "M12 13a1.5 1.5 0 1 0 0-3 1.5 1.5 0 0 0 0 3zM8.5 15a5 5 0 0 1 0-7M15.5 8a5 5 0 0 1 0 7M6 17.5a8.5 8.5 0 0 1 0-12M18 5.5a8.5 8.5 0 0 1 0 12",
    forward: "M9 5l7 7-7 7",
    user: "M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4.5 20a7.5 7.5 0 0 1 15 0",
    note: "M9 17.5V6l10-2v11.5M9 17.5a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0zM19 15.5a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0z",
  } as const;
  export type IconName = keyof typeof paths;
  const filled: IconName[] = ["play", "pause", "next", "previous"];
</script>

<script lang="ts">
  let { name, size = 20 }: { name: IconName; size?: number } = $props();
  const fill = $derived(filled.includes(name));
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  aria-hidden="true"
  fill={fill ? "currentColor" : "none"}
  stroke={fill ? "none" : "currentColor"}
  stroke-width="1.8"
  stroke-linecap="round"
  stroke-linejoin="round"
>
  <path d={paths[name]} />
</svg>
