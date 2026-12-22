// Theme packs: a look made of data. A pack is a manifest and a list of design tokens (the
// CSS variables in styles/tokens.css) for each mode; it starts from one of Melo's own styles
// and changes only what it lists. A pack cannot hold scripts or free CSS, so installing one
// can change how Melo looks and nothing else.
//
// This file has no imports so the build check can run the very same code on packs.

export const PACK_API_VERSION = 1;

export type PackBase = "melo" | "dot";
export type PackMode = "light" | "dark" | "black";

export interface PackManifest {
  id: string;
  name: string;
  version: string;
  apiVersion: number;
  minAppVersion?: string;
  author: { name: string; github: string };
  description: string;
  license: string;
  base: PackBase;
  tags?: string[];
  /** Three colours for a store card: background, surface, accent. */
  swatch?: [string, string, string];
}

/** Tokens for every mode (`all`), and for one mode, which wins over `all`. */
export interface PackTokens {
  all?: Record<string, string>;
  light?: Record<string, string>;
  dark?: Record<string, string>;
  black?: Record<string, string>;
}

export interface Pack {
  manifest: PackManifest;
  tokens: PackTokens;
}

export interface PackResult {
  ok: boolean;
  errors: string[];
  pack?: Pack;
}

/** The names a pack may set. Layout sizes, the glass veil and anything computed at run time
 * are not here on purpose: those stay Melo's. */
const ALLOWED: RegExp[] = [
  /^--(bg|surface-1|surface-2|surface-3|surface-solid|border|text-primary|text-secondary|text-muted)$/,
  /^--(accent|accent-strong|on-accent|selected-bg|selected-bg-hover|on-selected|danger|warning|focus-ring|brand-light|brand-deep|on-brand)$/,
  /^--radius-(sm|md|lg|pill|round|art|card|bar|line)$/,
  /^--font-(sans|mono|display|label)$/,
  /^--text-(xs|sm|md|lg|xl|2xl)$/,
  /^--(weight-(regular|medium|bold)|leading-(tight|normal)|label-case|label-tracking|icon-stroke|border-width)$/,
  /^--(button|switch|slider|seg|bar|cover|tip|scroll|input|search|panel)-[a-z0-9-]+$/,
  /^--shadow-(1|menu|dialog|art|panel|toast|raised)$/,
  /^--(rim|scrim)$/,
  /^--duration-(fast|normal|slow)$/,
  /^--ease-(standard|emphasized)$/,
  /^--spring-(snappy|gentle|bouncy)(-ms)?$/,
  /^--backdrop-(aurora-size|aurora-speed|aurora-opacity|mesh-spread|grain-opacity)$/,
  /^--lyrics-(unsung|edge|shine|glow|glow-strength|ink|ink-colour|dot|dot-ahead|blur|shrink)$/,
  /^--scene-(platter|groove|label-ring|arm|arm-shadow|reel|tape|window|dot-on|dot-off|glow)$/,
  /^--stage-(bg|fg|fg-strong|fg-soft|fg-dim|fg-faint|line-idle|line-soon|line-hover|chip|chip-hover|sung-base|tint-mix|sung-tint)$/,
];

const MODES: PackMode[] = ["light", "dark", "black"];
const MAX_TOKENS = 300;
const MAX_VALUE = 240;

export function isAllowedToken(name: string): boolean {
  return ALLOWED.some((re) => re.test(name));
}

/** A value is plain design data: colours, lengths, numbers, keywords, gradients, font
 * names. No url(), @-rules, escapes, braces or semicolons, and `var()` only of allowed
 * names. */
export function safeValue(value: unknown): value is string {
  if (typeof value !== "string") return false;
  const v = value.trim();
  if (!v || v.length > MAX_VALUE) return false;
  if (/[;{}<>\\@]|url\s*\(|expression\s*\(|image-set\s*\(|\/\*|\*\//i.test(v)) return false;
  for (const m of v.matchAll(/var\(\s*(--[a-z0-9-]+)/gi)) {
    if (!isAllowedToken(m[1]!)) return false;
  }
  return /^[\w\s#%.,:/()'"+*-]+$/.test(v);
}

function checkBlock(label: string, block: unknown, errors: string[]): Record<string, string> {
  const out: Record<string, string> = {};
  if (block === undefined) return out;
  if (block === null || typeof block !== "object" || Array.isArray(block)) {
    errors.push(`tokens.${label} must be an object`);
    return out;
  }
  for (const [name, value] of Object.entries(block)) {
    if (!isAllowedToken(name)) errors.push(`tokens.${label}: ${name} is not a token a pack may set`);
    else if (!safeValue(value)) errors.push(`tokens.${label}: the value of ${name} is not allowed`);
    else out[name] = value.trim();
  }
  return out;
}

const SLUG = /^[a-z0-9]+(?:-[a-z0-9]+)*$/;
const SEMVER = /^\d+\.\d+\.\d+$/;
const HEX = /^#[0-9a-f]{6}$/i;

/** Checks a manifest and its tokens. On success `pack` holds the cleaned copy. */
export function validatePack(manifest: unknown, tokens: unknown): PackResult {
  const errors: string[] = [];
  const m = (manifest ?? {}) as Record<string, unknown>;
  const text = (v: unknown, max: number) => typeof v === "string" && v.trim().length > 0 && v.length <= max;

  if (typeof m.id !== "string" || !SLUG.test(m.id) || m.id.length > 48) errors.push("id must be lowercase kebab-case, at most 48 characters");
  if (!text(m.name, 48)) errors.push("name is required, at most 48 characters");
  if (typeof m.version !== "string" || !SEMVER.test(m.version)) errors.push("version must look like 1.0.0");
  if (m.apiVersion !== PACK_API_VERSION) errors.push(`apiVersion must be ${PACK_API_VERSION}`);
  if (m.minAppVersion !== undefined && (typeof m.minAppVersion !== "string" || !SEMVER.test(m.minAppVersion))) {
    errors.push("minAppVersion must look like 1.0.0");
  }
  const a = (m.author ?? {}) as Record<string, unknown>;
  if (!text(a.name, 48) || typeof a.github !== "string" || !/^[A-Za-z0-9-]{1,39}$/.test(a.github)) {
    errors.push("author needs a name and a github handle");
  }
  if (!text(m.description, 200)) errors.push("description is required, at most 200 characters");
  if (typeof m.license !== "string" || !/^[A-Za-z0-9.+-]{2,40}$/.test(m.license)) errors.push("license must be an SPDX id such as MIT or CC-BY-4.0");
  if (m.base !== "melo" && m.base !== "dot") errors.push('base must be "melo" or "dot"');
  if (m.tags !== undefined && (!Array.isArray(m.tags) || m.tags.length > 8 || m.tags.some((t) => typeof t !== "string" || !/^[a-z0-9-]{1,24}$/.test(t)))) {
    errors.push("tags must be at most 8 lowercase words");
  }
  if (m.swatch !== undefined && (!Array.isArray(m.swatch) || m.swatch.length !== 3 || m.swatch.some((c) => typeof c !== "string" || !HEX.test(c)))) {
    errors.push("swatch must be three #rrggbb colours");
  }

  const t = (tokens ?? {}) as Record<string, unknown>;
  if (tokens === null || typeof tokens !== "object" || Array.isArray(tokens)) errors.push("tokens must be an object");
  for (const key of Object.keys(t)) {
    if (key !== "all" && !MODES.includes(key as PackMode)) errors.push(`tokens.${key}: only all, light, dark and black are allowed`);
  }
  const clean: PackTokens = {};
  let count = 0;
  for (const key of ["all", ...MODES] as const) {
    const block = checkBlock(key, t[key], errors);
    if (t[key] !== undefined) clean[key] = block;
    count += Object.keys(block).length;
  }
  if (count === 0) errors.push("a pack must set at least one token");
  if (count > MAX_TOKENS) errors.push(`a pack may set at most ${MAX_TOKENS} tokens`);

  if (errors.length > 0) return { ok: false, errors };
  return { ok: true, errors, pack: { manifest: m as unknown as PackManifest, tokens: clean } };
}

function block(selector: string, tokens: Record<string, string> | undefined): string {
  const lines = Object.entries(tokens ?? {}).map(([k, v]) => `  ${k}: ${v};`);
  return lines.length ? `${selector} {\n${lines.join("\n")}\n}\n` : "";
}

/** The stylesheet for a pack: variables only, under `[data-pack="<id>"]` on the root element
 * or on a preview card. Each mode block repeats the `all` tokens, so a pack's `all` is never
 * outranked by the base style's own per-mode rules. */
export function packCss(pack: Pack): string {
  const root = `:is(:root, .pack-preview)[data-pack="${pack.manifest.id}"]`;
  return (
    block(root, pack.tokens.all) +
    MODES.map((mode) => block(`${root}[data-theme="${mode}"]`, tokensFor(pack, mode))).join("")
  );
}

/** What a pack means for one mode: its `all` block with that mode's block on top. */
export function tokensFor(pack: Pack, mode: PackMode): Record<string, string> {
  return { ...pack.tokens.all, ...pack.tokens[mode] };
}
