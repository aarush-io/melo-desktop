// The app font: a short list of pairs, a face for titles and one for text, all bundled so they
// work offline. Each is loaded only once it is picked (or shown in Settings).
//
// The choice is set as `--user-font-text` and `--user-font-display`, which the tokens read
// under the style's own: a style with a face of its own for titles (Dot's mono) keeps it, and
// a theme pack that sets its fonts wins.

export interface FontPair {
  id: string;
  name: string;
  /** For titles and big numbers. */
  display: string;
  /** For everything else. */
  text: string;
  load: () => Promise<unknown>;
  /** The title face has one weight only; drawing a fake bold of it looks smeared. */
  oneWeight?: boolean;
}

const sans = `system-ui, "Segoe UI", sans-serif`;
/** Melo's own face, as the tokens have it, for its preview in Settings. */
export const MELO_FACE = `"Inter", "Segoe UI Variable", "Segoe UI", ${sans}`;

export const FONTS: FontPair[] = [
  { id: "", name: "Melo", display: "", text: "", load: async () => {} },
  {
    id: "editorial",
    name: "Editorial",
    display: `"Fraunces Variable", Georgia, serif`,
    text: `"Source Sans 3 Variable", ${sans}`,
    load: () =>
      Promise.all([
        import("@fontsource-variable/fraunces/wght.css"),
        import("@fontsource-variable/source-sans-3/wght.css"),
      ]),
  },
  {
    id: "modern",
    name: "Modern",
    display: `"Manrope Variable", ${sans}`,
    text: `"Manrope Variable", ${sans}`,
    load: () => import("@fontsource-variable/manrope/wght.css"),
  },
  {
    id: "lively",
    name: "Lively",
    display: `"Bricolage Grotesque Variable", ${sans}`,
    text: `"Figtree Variable", ${sans}`,
    load: () =>
      Promise.all([
        import("@fontsource-variable/bricolage-grotesque/wght.css"),
        import("@fontsource-variable/figtree/wght.css"),
      ]),
  },
  {
    id: "soft",
    name: "Soft",
    display: `"Nunito Variable", ${sans}`,
    text: `"Nunito Variable", ${sans}`,
    load: () => import("@fontsource-variable/nunito/wght.css"),
  },
  {
    id: "classic",
    name: "Classic",
    display: `"Instrument Serif", Georgia, serif`,
    oneWeight: true,
    text: `"Instrument Sans Variable", ${sans}`,
    load: () =>
      Promise.all([
        import("@fontsource/instrument-serif/400.css"),
        import("@fontsource-variable/instrument-sans/wght.css"),
      ]),
  },
  {
    id: "technical",
    name: "Technical",
    display: `"Space Grotesk Variable", ${sans}`,
    text: `"IBM Plex Sans Variable", ${sans}`,
    load: () =>
      Promise.all([
        import("@fontsource-variable/space-grotesk/wght.css"),
        import("@fontsource-variable/ibm-plex-sans/wght.css"),
      ]),
  },
  {
    id: "code",
    name: "Code",
    display: `"JetBrains Mono Variable", ui-monospace, monospace`,
    text: `"JetBrains Mono Variable", ui-monospace, monospace`,
    load: () => import("@fontsource-variable/jetbrains-mono/wght.css"),
  },
  {
    id: "inter",
    name: "Inter",
    display: `"Inter Variable", ${sans}`,
    text: `"Inter Variable", ${sans}`,
    load: () => import("@fontsource-variable/inter/wght.css"),
  },
];

export function fontPair(id: string): FontPair {
  return FONTS.find((f) => f.id === id) ?? FONTS[0]!;
}

let applied = "";

/** Uses the pair `id` across the app; an unknown id or "" is Melo's own. */
export async function applyFont(id: string): Promise<void> {
  const pair = fontPair(id);
  applied = pair.id;
  await pair.load().catch(() => {});
  // A later pick may have come in while this one loaded.
  if (applied !== pair.id) return;
  const root = document.documentElement.style;
  if (!pair.text) {
    root.removeProperty("--user-font-text");
    root.removeProperty("--user-font-display");
    root.removeProperty("font-synthesis-weight");
    return;
  }
  root.setProperty("--user-font-text", pair.text);
  root.setProperty("--user-font-display", pair.display);
  // Inherited, so bold titles in that face show its one weight instead of a fake bold.
  if (pair.oneWeight) root.setProperty("font-synthesis-weight", "none");
  else root.removeProperty("font-synthesis-weight");
}

/** Loads every pair, for the previews in Settings. */
export function loadAllFonts(): Promise<unknown> {
  return Promise.all(FONTS.map((f) => f.load().catch(() => {})));
}
