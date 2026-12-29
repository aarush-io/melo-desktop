<script lang="ts" module>
  // Simple 24×24 line icons drawn for Melo.
  const paths = {
    play: "M8 5.5v13l11-6.5z",
    eyedropper: "M14.5 6.5 17.5 9.5M13 5l1.8-1.8a2.1 2.1 0 0 1 3 0l3 3a2.1 2.1 0 0 1 0 3L19 11M13 5l6 6M15.5 8.5 7 17l-3 1 1-3 8.5-8.5",
    copy: "M9 9h10v11H9zM15 9V5a1 1 0 0 0-1-1H6a1 1 0 0 0-1 1v10a1 1 0 0 0 1 1h3",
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
    home: "M4 10.5 12 4l8 6.5V20h-5.5v-6h-5v6H4z",
    library: "M5 4v16M9.5 4v16M14 5l4.5 15",
    lyrics: "M12 14a3 3 0 0 0 3-3V6a3 3 0 0 0-6 0v5a3 3 0 0 0 3 3zM6.5 11a5.5 5.5 0 0 0 11 0M12 16.5V20M9 20h6",
    moon: "M19.5 14.5A7.5 7.5 0 0 1 9.5 4.5a7.5 7.5 0 1 0 10 10z",
    expand: "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5",
    collapse: "M9 4v5H4M15 4v5h5M9 20v-5H4M15 20v-5h5",
    down: "M6 9l6 6 6-6",
    download: "M12 4v11M7.5 10.5 12 15l4.5-4.5M5 19h14",
    check: "M5 12.5 10 17l9-10",
    link: "M10 14a4 4 0 0 0 5.66 0l3-3a4 4 0 0 0-5.66-5.66l-1 1M14 10a4 4 0 0 0-5.66 0l-3 3a4 4 0 0 0 5.66 5.66l1-1",
    users: "M9 11a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7zM2.5 20a6.5 6.5 0 0 1 13 0M16 4.5a3.5 3.5 0 0 1 0 6.5M18 14a6.5 6.5 0 0 1 3.5 6",
    heart: "M12 20s-7.5-4.6-7.5-10A4.5 4.5 0 0 1 12 7.3 4.5 4.5 0 0 1 19.5 10c0 5.4-7.5 10-7.5 10z",
    settings: "M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM19 12a7 7 0 0 0-.1-1.2l2-1.6-2-3.4-2.4 1a7 7 0 0 0-2-1.2L14 3h-4l-.5 2.6a7 7 0 0 0-2 1.2l-2.4-1-2 3.4 2 1.6a7 7 0 0 0 0 2.4l-2 1.6 2 3.4 2.4-1a7 7 0 0 0 2 1.2L10 21h4l.5-2.6a7 7 0 0 0 2-1.2l2.4 1 2-3.4-2-1.6c.1-.4.1-.8.1-1.2z",
    palette: "M12 3a9 9 0 1 0 0 18c1.4 0 2-1 1.5-2.2-.5-1.2.3-2.3 1.7-2.3H17a4 4 0 0 0 4-4c0-5-4-9.5-9-9.5zM7.5 11h.01M10 7.5h.01M14.5 7.5h.01M17 11h.01",
    sliders: "M4 7h10M18 7h2M4 17h4M12 17h8M16 5v4M10 15v4",
    globe: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM3.5 9h17M3.5 15h17M12 3c2.5 2.5 3.5 5.5 3.5 9s-1 6.5-3.5 9c-2.5-2.5-3.5-5.5-3.5-9s1-6.5 3.5-9z",
    puzzle: "M10 4.5a2 2 0 1 1 4 0V6h4v4h1.5a2 2 0 1 1 0 4H18v4h-4v-1.5a2 2 0 1 0-4 0V18H6v-4h1.5a2 2 0 1 0 0-4H6V6h4z",
    mini: "M4 6h16v12H4zM12 12h6v4h-6z",
    offline: "M4 4l16 16M8.5 8.6A5 5 0 0 0 7 12M5 9.5a9 9 0 0 0-1 2.5M12 18h.01M9.5 15a4 4 0 0 1 5 0M16.5 11.5a5 5 0 0 0-2-1.8M19 9a9 9 0 0 0-8.5-3",
    pencil: "M5 19h3.5L19 8.5 15.5 5 5 15.5zM13 7.5l3.5 3.5",
    trash: "M5 7h14M10 7V5h4v2M7 7l1 13h8l1-13",
    history: "M4.5 12a7.5 7.5 0 1 0 2.2-5.3L4.5 9M4.5 4.5V9H9M12 8v4.5l3 2",
    sidebar: "M4 5h16v14H4zM9.5 5v14",
    pin: "M9 4h6l-1 6 3 3H7l3-3zM12 13v7",
    more: "M4.8 12a1 1 0 1 0 2 0 1 1 0 1 0-2 0M11 12a1 1 0 1 0 2 0 1 1 0 1 0-2 0M17.2 12a1 1 0 1 0 2 0 1 1 0 1 0-2 0",
    minimize: "M6 12h12",
    maximize: "M6.5 6.5h11v11h-11z",
    restore: "M6.5 9.5h8v8h-8zM9.5 9.5v-3h8v8h-3",
    command: "M9 6a3 3 0 1 0-3 3h12a3 3 0 1 0-3-3v12a3 3 0 1 0 3-3H6a3 3 0 1 0 3 3z",
  } as const;
  export type IconName = keyof typeof paths;
  const filled: IconName[] = ["play", "pause", "next", "previous"];
</script>

<script lang="ts">
  let {
    name,
    size = 20,
    full = false,
  }: {
    name: IconName;
    size?: number;
    /** Filled in, for a heart that is on. */
    full?: boolean;
  } = $props();
  const fill = $derived(filled.includes(name));
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  aria-hidden="true"
  fill={fill || full ? "currentColor" : "none"}
  stroke={fill ? "none" : "currentColor"}
  style:stroke-width="var(--icon-stroke)"
  stroke-linecap="round"
  stroke-linejoin="round"
>
  <path d={paths[name]} />
</svg>
