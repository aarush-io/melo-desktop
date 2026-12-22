// The mini-player's styles. Their window sizes are in src-tauri/src/mini.rs.

export type MiniStyle = "bar" | "card" | "record" | "lyrics";

export const MINI_STYLES: { id: MiniStyle; label: string }[] = [
  { id: "bar", label: "Bar" },
  { id: "card", label: "Card" },
  { id: "record", label: "Record" },
  { id: "lyrics", label: "Lyrics" },
];

/** The style by that name, or the bar. */
export const miniStyleOf = (name: string | null): MiniStyle => MINI_STYLES.find((m) => m.id === name)?.id ?? "bar";
