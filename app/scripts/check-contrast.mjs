// Checks that every theme's colours stay readable: words 4.5:1 against what they sit on,
// buttons and marks 3:1. Reads src/styles/tokens.css, so a style added there is checked
// without touching this file. Liquid Glass is checked with the app's own veil code
// (src/lib/veil.ts, run as is) over a spread of covers, so what is checked is what ships.
// Run by `npm run check`.

import { readdirSync, readFileSync, existsSync } from "node:fs";
import { fileURLToPath } from "node:url";
import ts from "typescript";

// The veil code is TypeScript with no imports; it is turned into plain JavaScript here, so
// this runs on any Node and not only ones that read TypeScript.
const veilSource = readFileSync(fileURLToPath(new URL("../src/lib/veil.ts", import.meta.url)), "utf8");
const veil = await import(
  "data:text/javascript;base64," +
    Buffer.from(ts.transpileModule(veilSource, { compilerOptions: { module: "ES2022", target: "ES2022" } }).outputText).toString("base64")
);

const packSource = readFileSync(fileURLToPath(new URL("../src/lib/pack.ts", import.meta.url)), "utf8");
const packLib = await import(
  "data:text/javascript;base64," +
    Buffer.from(ts.transpileModule(packSource, { compilerOptions: { module: "ES2022", target: "ES2022" } }).outputText).toString("base64")
);

const css = readFileSync(fileURLToPath(new URL("../src/styles/tokens.css", import.meta.url)), "utf8")
  .replace(/\/\*[\s\S]*?\*\//g, "");

// Rules as { selectors, vars }.
const rules = [];
for (const m of css.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
  const vars = {};
  for (const d of m[2].matchAll(/(--[\w-]+)\s*:\s*([^;]+);/g)) vars[d[1]] = d[2].trim();
  rules.push({ selector: m[1].trim().replace(/\s+/g, " "), vars });
}

// The variables a theme has in a style. "solid" is Melo's own style; "glass" and "frost" are
// Liquid Glass, clear and frosted.
function varsFor(theme, surface) {
  const out = {};
  const glass = surface === "glass" || surface === "frost";
  const variant = surface === "frost" ? "frosted" : "clear";
  for (const r of rules) {
    const s = r.selector;
    const styled = s.includes("[data-style=");
    const themed = s.includes("[data-theme=");
    const root = /(^|,\s*):root\b/.test(s);
    if (!styled) {
      if (!themed && root) Object.assign(out, r.vars);
      else if (themed && (s.includes(`[data-theme="${theme}"]`) || (root && theme === "light"))) Object.assign(out, r.vars);
    } else if (surface === "dot" && s.includes('[data-style="dot"]')) {
      if (themed && !s.includes(`[data-theme="${theme}"]`)) continue;
      Object.assign(out, r.vars);
    } else if (glass && s.includes('[data-style="liquid_glass"]')) {
      if (themed && !s.includes(`[data-theme="${theme}"]`)) continue;
      if (s.includes("[data-glass=") && !s.includes(`[data-glass="${variant}"]`)) continue;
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
  check(failures, "--on-accent on --accent-strong (button hover)", vars["--on-accent"], parseColour(vars["--accent-strong"], vars), 4.5, vars, theme, "solid", failures);
  check(failures, "--accent on --bg", "--accent", bg, 3, vars, theme, "solid", failures);
  check(failures, "--danger on --surface-1", "--danger", surface, 3, vars, theme, "solid", failures);
  check(failures, "--on-danger on --danger-strong", "--on-danger", parseColour(vars["--danger-strong"], vars), 4.5, vars, theme, "solid", failures);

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

  // Dot is solid like Melo, with its own colours: the same pairs must hold.
  {
    const dv = varsFor(theme, "dot");
    const dbg = parseColour(dv["--bg"], dv);
    for (const g of ["--bg", "--surface-1", "--surface-2", "--surface-3"]) {
      const ground = over(parseColour(dv[g], dv), dbg);
      for (const t of ["--text-primary", "--text-secondary", "--text-muted"]) {
        check(failures, `Dot ${t} on ${g}`, t, ground, 4.5, dv, theme, "dot", failures);
      }
    }
    const dsurface = over(parseColour(dv["--surface-1"], dv), dbg);
    check(failures, "Dot --on-accent on --accent", dv["--on-accent"], parseColour(dv["--accent"], dv), 4.5, dv, theme, "dot", failures);
    check(failures, "Dot --on-accent on --accent-strong (button hover)", dv["--on-accent"], parseColour(dv["--accent-strong"], dv), 4.5, dv, theme, "dot", failures);
    check(failures, "Dot --accent on --bg", "--accent", dbg, 3, dv, theme, "dot", failures);
    check(failures, "Dot --accent on --surface-1", "--accent", dsurface, 3, dv, theme, "dot", failures);
    check(failures, "Dot --danger on --surface-1", "--danger", dsurface, 3, dv, theme, "dot", failures);
    const dstage = parseColour(dv["--stage-bg"], dv);
    for (const t of ["--stage-fg", "--stage-fg-strong", "--stage-fg-soft", "--stage-fg-dim", "--stage-fg-faint", "--stage-line-soon"]) {
      check(failures, `Dot ${t} on --stage-bg`, t, dstage, 4.5, dv, theme, "dot-stage", failures);
    }
    check(failures, "Dot --stage-line-idle on --stage-bg", "--stage-line-idle", dstage, 3, dv, theme, "dot-stage", failures);
  }

  for (const surf of ["glass", "frost"]) {
    const gv = varsFor(theme, surf);
    const px = (name) => {
      const c = parseColour(gv[name], gv);
      return c ?? null;
    };
    const veilColour = px("--glass-veil");
    const floor = Number(resolve(gv["--glass-veil-floor"] ?? "", gv));
    const looks = [px("--surface-1"), px("--surface-2"), px("--surface-3"), px("--float-bg")];
    const words = ["--text-primary", "--text-secondary", "--text-muted"].map((n) => px(n));
    if (!veilColour || !Number.isFinite(floor) || looks.some((c) => !c) || words.some((c) => !c)) {
      failures.push(`${theme}/${surf}: could not read the glass tokens`);
      continue;
    }
    const look = {
      veil: veilColour.slice(0, 3),
      floor,
      surfaces: looks.slice(0, 3),
      float: looks[3],
      text: words.map((w) => w.slice(0, 3)),
    };
    const stageBg = px("--stage-bg");
    const stageWords = ["--stage-fg", "--stage-fg-strong", "--stage-fg-soft", "--stage-fg-dim", "--stage-fg-faint", "--stage-line-soon"].map((n) => [n, px(n)]);

    // Covers that are hard in different ways: the extremes, grey, and bright or busy colours,
    // and the mint shown when nothing is playing.
    const covers = {
      "a black cover": [0, 0, 0],
      "a white cover": [255, 255, 255],
      "a grey cover": [128, 128, 128],
      "a yellow cover": [255, 230, 0],
      "a red cover": [215, 38, 61],
      "a blue cover": [30, 60, 220],
      "a pale green cover": [215, 255, 240],
      "Melo's mint": [143, 227, 188],
    };
    for (const [name, cover] of Object.entries(covers)) {
      const alpha = veil.veilAlpha(cover, look);
      const worst = veil.worstContrast(cover, alpha, look);
      checked++;
      if (worst < 4.5) failures.push(`${theme}/${surf}: words over ${name} are ${worst.toFixed(2)}:1, needs 4.5:1`);
      // The full-screen song view: white words on its own dark glass over the same backdrop.
      if (stageBg) {
        const backdrop = veil.over([...look.veil, alpha], cover);
        const ground = veil.over(stageBg, backdrop);
        for (const [n, w] of stageWords) {
          if (!w) continue;
          checked++;
          const wordOnGround = veil.over(w, ground);
          const r = veil.contrast(wordOnGround, ground);
          if (r < 4.5) failures.push(`${theme}/${surf}: ${n} on the song view over ${name} is ${r.toFixed(2)}:1, needs 4.5:1`);
        }
      }
    }
    // With no cover known the veil has to be enough over anything.
    const safe = veil.safeVeilAlpha(look);
    for (const [name, cover] of Object.entries(covers)) {
      checked++;
      const worst = veil.worstContrast(cover, safe, look);
      if (worst < 4.5) failures.push(`${theme}/${surf}: the unknown-cover veil leaves words over ${name} at ${worst.toFixed(2)}:1, needs 4.5:1`);
    }
  }
}

// Theme packs (app/packs/*, which ship with Melo, and themes/*, which the store offers): each must be a valid pack, and its colours, laid over the style
// it starts from, must pass the same pairs the built-in styles do.
const packRoots = [fileURLToPath(new URL("../packs/", import.meta.url)), fileURLToPath(new URL("../../themes/", import.meta.url))];
const packDirs = packRoots.flatMap((root) =>
  existsSync(root) ? readdirSync(root, { withFileTypes: true }).filter((d) => d.isDirectory()).map((d) => ({ name: d.name, root })) : [],
);
for (const dir of packDirs) {
  const read = (f) => JSON.parse(readFileSync(dir.root + dir.name + "/" + f, "utf8"));
  const result = packLib.validatePack(read("manifest.json"), read("tokens.json"));
  if (!result.ok) {
    for (const e of result.errors) failures.push(`pack ${dir.name}: ${e}`);
    continue;
  }
  const pack = result.pack;
  if (pack.manifest.id !== dir.name) failures.push(`pack ${dir.name}: id must match the folder name`);
  for (const theme of ["light", "dark", "black"]) {
    const pv = { ...varsFor(theme, pack.manifest.base === "dot" ? "dot" : "solid"), ...packLib.tokensFor(pack, theme) };
    const label = `pack ${pack.manifest.id}`;
    const pbg = parseColour(pv["--bg"], pv);
    for (const g of ["--bg", "--surface-1", "--surface-2", "--surface-3"]) {
      const ground = over(parseColour(pv[g], pv), pbg);
      for (const t of ["--text-primary", "--text-secondary", "--text-muted"]) {
        check(failures, `${label}: ${t} on ${g}`, t, ground, 4.5, pv, theme, "pack", failures);
      }
    }
    const psurface = over(parseColour(pv["--surface-1"], pv), pbg);
    check(failures, `${label}: --on-accent on --accent`, pv["--on-accent"], parseColour(pv["--accent"], pv), 4.5, pv, theme, "pack", failures);
    check(failures, `${label}: --on-accent on --accent-strong (button hover)`, pv["--on-accent"], parseColour(pv["--accent-strong"], pv), 4.5, pv, theme, "pack", failures);
    check(failures, `${label}: --accent on --bg`, "--accent", pbg, 3, pv, theme, "pack", failures);
    check(failures, `${label}: --accent on --surface-1`, "--accent", psurface, 3, pv, theme, "pack", failures);
    // Filled and selected controls, when the pack paints them with a colour of its own.
    if (pv["--selected-bg"] && pv["--on-selected"]) {
      check(failures, `${label}: --on-selected on --selected-bg`, pv["--on-selected"], parseColour(pv["--selected-bg"], pv), 4.5, pv, theme, "pack", failures);
      if (pv["--selected-bg-hover"]) check(failures, `${label}: --on-selected on --selected-bg-hover`, pv["--on-selected"], parseColour(pv["--selected-bg-hover"], pv), 4.5, pv, theme, "pack", failures);
    }
    const pstage = parseColour(pv["--stage-bg"], pv);
    for (const t of ["--stage-fg", "--stage-fg-strong", "--stage-fg-soft", "--stage-fg-dim", "--stage-fg-faint", "--stage-line-soon"]) {
      check(failures, `${label}: ${t} on --stage-bg`, t, pstage, 4.5, pv, theme, "pack", failures);
    }
  }
}

// The validator itself: things a pack must never be able to do.
const okManifest = { id: "t", name: "T", version: "1.0.0", apiVersion: 1, author: { name: "A", github: "a" }, description: "d", license: "MIT", base: "melo" };
const trial = (tokens, manifest = okManifest) => packLib.validatePack(manifest, tokens).ok;
const mustPass = [["a plain colour", { all: { "--accent": "#ff0000" } }], ["a gradient", { all: { "--bar-mask": "radial-gradient(circle at 50% 50%, #000 34%, transparent 38%) 0 50% / 10px 10px repeat-x" } }]];
const mustFail = [
  ["url()", { all: { "--cover-filter": "url(https://evil.example/x.svg#f)" } }],
  ["an @import", { all: { "--accent": "red; @import 'x'" } }],
  ["a closing brace", { all: { "--accent": "red} body{display:none" } }],
  ["a layout token", { all: { "--sidebar-width": "10px" } }],
  ["a made-up token", { all: { "--evil": "1" } }],
  ["var() of a token that is not allowed", { all: { "--accent": "var(--sidebar-width)" } }],
  ["an unknown mode", { sepia: { "--accent": "red" } }],
  ["nothing at all", { all: {} }],
];
for (const [what, tokens] of mustPass) if (!trial(tokens)) failures.push(`pack validator: should accept ${what}`);
for (const [what, tokens] of mustFail) if (trial(tokens)) failures.push(`pack validator: must refuse ${what}`);
if (trial({ all: { "--accent": "red" } }, { ...okManifest, id: "Bad Id" })) failures.push("pack validator: must refuse a bad id");
if (trial({ all: { "--accent": "red" } }, { ...okManifest, apiVersion: 2 })) failures.push("pack validator: must refuse another apiVersion");
checked += mustPass.length + mustFail.length + 2;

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
console.log(`Contrast check passed: ${checked} pairs in Light, Dark and Black and Liquid Glass, clear and frosted, and ${packDirs.length} theme pack(s).`);
