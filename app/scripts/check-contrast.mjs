// Checks that every theme's colours stay readable: words 4.5:1 against what they sit on,
// buttons and marks 3:1. Reads src/styles/tokens.css, so a style added there is checked
// without touching this file. Glass and Frost are checked against the worst covers (black,
// white, mid grey) and reported as advice for now. Run by `npm run check`.

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const css = readFileSync(fileURLToPath(new URL("../src/styles/tokens.css", import.meta.url)), "utf8")
  .replace(/\/\*[\s\S]*?\*\//g, "");

// Rules as { selectors, vars }.
const rules = [];
for (const m of css.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
  const vars = {};
  for (const d of m[2].matchAll(/(--[\w-]+)\s*:\s*([^;]+);/g)) vars[d[1]] = d[2].trim();
  rules.push({ selector: m[1].trim().replace(/\s+/g, " "), vars });
}

function varsFor(theme, surface) {
  const out = {};
  for (const r of rules) {
    const s = r.selector;
    const themed = s.includes("[data-theme=");
    const surfaced = s.includes("[data-surface=");
    const hasTheme = s.includes(`[data-theme="${theme}"]`);
    const hasSurface = s.includes(`[data-surface="${surface}"]`) || s.includes(`data-surface="glass"], [data-surface="frost"]`) && surface !== "solid";
    const root = /(^|,\s*):root\b/.test(s);
    if (!themed && !surfaced && root) Object.assign(out, r.vars);
    else if (themed && !surfaced && (hasTheme || (root && theme === "light"))) Object.assign(out, r.vars);
  }
  if (surface !== "solid") {
    for (const r of rules) {
      const s = r.selector;
      const themed = s.includes("[data-theme=");
      if (!s.includes("[data-surface=")) continue;
      const matchesSurface = s.includes(`[data-surface="${surface}"]`) || s.includes(`[data-surface="glass"], [data-surface="frost"]`);
      if (!matchesSurface) continue;
      if (themed && !s.includes(`[data-theme="${theme}"]`)) continue;
      Object.assign(out, r.vars);
    }
  }
  return out;
}

function resolve(v, vars, depth = 0) {
  if (depth > 8) return v;
  const out = v.replace(/var\((--[\w-]+)(?:,\s*([^)]+))?\)/g, (_, name, fallback) =>
    vars[name] !== undefined ? vars[name] : (fallback ?? ""),
  );
  return out === v ? out : resolve(out, vars, depth + 1);
}

function parseColour(raw, vars) {
  if (raw === undefined) return null;
  let v = resolve(raw, vars).trim();
  v = v.replace(/calc\(\s*([\d.]+)%\s*([-+])\s*([\d.]+)%\s*\)/g, (_, a, op, b) =>
    `${op === "-" ? a - b : Number(a) + Number(b)}%`,
  );
  if (v === "transparent") return [0, 0, 0, 0];
  let m = v.match(/^#([0-9a-f]{3}|[0-9a-f]{6})$/i);
  if (m) {
    const h = m[1].length === 3 ? [...m[1]].map((c) => c + c).join("") : m[1];
    return [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16)).concat(1);
  }
  m = v.match(/^rgb\(\s*([\d.]+)\s+([\d.]+)\s+([\d.]+)(?:\s*\/\s*([\d.]+)(%?))?\s*\)$/);
  if (m) {
    const a = m[4] === undefined ? 1 : m[5] ? m[4] / 100 : Number(m[4]);
    return [Number(m[1]), Number(m[2]), Number(m[3]), a];
  }
  return null;
}

const over = (top, under) => {
  const a = top[3];
  return [0, 1, 2].map((i) => top[i] * a + under[i] * (1 - a)).concat(1);
};
const lum = ([r, g, b]) => {
  const f = (c) => ((c /= 255) <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
  return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
};
const ratio = (a, b) => {
  const [hi, lo] = [lum(a), lum(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
};

const failures = [];
const advice = [];
let checked = 0;

// Gaps that were already there when this check was added. They are shown, not failed, so
// the check can stop new ones; each one is to be fixed by a deliberate colour change.
const knownGaps = new Set([
  "light/solid: --text-muted on --surface-2",
  "light/solid: --text-muted on --surface-3",
  "dark/solid: --text-muted on --surface-3",
  "black/solid: --text-muted on --surface-3",
]);

function check(list, label, fg, bg, min, vars, theme, surface, sink) {
  const f = parseColour(vars[fg] ?? fg, vars);
  const b = bg;
  if (!f || !b) {
    sink.push(`${theme}/${surface}: could not read ${label} (${fg})`);
    return;
  }
  checked++;
  const r = ratio(over(f, b), b);
  if (r < min) sink.push(`${theme}/${surface}: ${label} is ${r.toFixed(2)}:1, needs ${min}:1`);
}

for (const theme of ["light", "dark", "black"]) {
  const vars = varsFor(theme, "solid");
  const bg = parseColour(vars["--bg"], vars);
  const grounds = ["--bg", "--surface-1", "--surface-2", "--surface-3"];
  for (const g of grounds) {
    const ground = over(parseColour(vars[g], vars), bg);
    for (const t of ["--text-primary", "--text-secondary", "--text-muted"]) {
      check(failures, `${t} on ${g}`, t, ground, 4.5, vars, theme, "solid", failures);
    }
  }
  const surface = over(parseColour(vars["--surface-1"], vars), bg);
  check(failures, "--on-accent on --accent", vars["--on-accent"], parseColour(vars["--accent"], vars), 4.5, vars, theme, "solid", failures);
  check(failures, "--accent on --bg", "--accent", bg, 3, vars, theme, "solid", failures);
  check(failures, "--danger on --surface-1", "--danger", surface, 3, vars, theme, "solid", failures);

  // The full-screen song view and the controls drawn over covers are the same in every
  // theme, so check them once, against the stage's own background.
  if (theme === "light") {
    const stage = parseColour(vars["--stage-bg"], vars);
    for (const t of ["--stage-fg", "--stage-fg-strong", "--stage-fg-soft", "--stage-fg-dim", "--stage-fg-faint", "--stage-line-soon"]) {
      check(failures, `${t} on --stage-bg`, t, stage, 4.5, vars, "any", "stage", failures);
    }
    // Lines not yet sung are meant to be dim; they only need to be visible.
    check(failures, "--stage-line-idle on --stage-bg", "--stage-line-idle", stage, 3, vars, "any", "stage", failures);
  }

  for (const surf of ["glass", "frost"]) {
    const gv = varsFor(theme, surf);
    const base = parseColour(gv["--glass-base"], gv);
    const veil = parseColour(gv["--glass-veil"], gv);
    const strength = Math.min(1, Number(gv["--glass-veil-strength"] ?? 1));
    if (!base || !veil) continue;
    for (const [name, cover] of [["a black cover", [0, 0, 0, 1]], ["a white cover", [255, 255, 255, 1]], ["a grey cover", [128, 128, 128, 1]]]) {
      // The cover is drawn over the base colour and fills the window, so it is what the veil
      // and the surfaces sit on.
      const veiled = over([veil[0], veil[1], veil[2], veil[3] * strength], cover);
      const ground = over(parseColour(gv["--surface-1"], gv), veiled);
      for (const t of ["--text-primary", "--text-secondary", "--text-muted"]) {
        check(advice, `${t} on ${name}`, t, ground, 4.5, gv, theme, surf, advice);
      }
    }
  }
}

if (advice.length) {
  console.log(`Advice (Glass and Frost, not yet enforced): ${advice.length} pairs under 4.5:1`);
  for (const a of advice) console.log("  " + a);
}
const known = failures.filter((f) => [...knownGaps].some((k) => f.startsWith(k + " is")));
const fresh = failures.filter((f) => !known.includes(f));
if (known.length) {
  console.log(`Known gaps (already there, not failing): ${known.length}`);
  for (const k of known) console.log("  " + k);
}
if (fresh.length) {
  console.error(`Contrast check failed: ${fresh.length} pairs`);
  for (const f of fresh) console.error("  " + f);
  process.exit(1);
}
console.log(`Contrast check passed: ${checked} pairs in Light, Dark and Black (and Glass and Frost as advice).`);
