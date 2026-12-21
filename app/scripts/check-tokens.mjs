// Keeps the look in the tokens: no colour, pixel corner or shadow written straight into a
// component. Styles work by changing tokens, so a value written into a component would not
// change with them. Run by `npm run check`.
//
// To allow a line on purpose (a colour that must be the same in every style), end it with
// `/* token-ok: why */`.

import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../src/", import.meta.url));

function files(dir) {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return files(path);
    return name.endsWith(".svelte") || name.endsWith(".css") ? [path] : [];
  });
}

const rules = [
  [/#[0-9a-fA-F]{3,8}\b/, "a colour written as #hex"],
  [/\b(?:rgba?|hsla?)\(/, "a colour written as rgb() or hsl()"],
  [/border-radius:\s*\d+px/, "a corner size in pixels"],
  [/box-shadow:\s*(?!var\(|none|inherit)\S/, "a shadow written out"],
  [/\bborder(?:-(?:top|right|bottom|left))?:\s*\d+px\b/, "an outline width in pixels"],
];

const problems = [];
for (const file of files(root)) {
  // The token files are where values belong.
  if (file.endsWith("tokens.css")) continue;
  const text = readFileSync(file, "utf8");
  // Only the style parts: .css files, and <style> blocks in Svelte files.
  const parts = file.endsWith(".css")
    ? [{ text, line: 1 }]
    : [...text.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)].map((m) => ({
        text: m[1],
        line: text.slice(0, m.index).split("\n").length,
      }));
  for (const part of parts) {
    part.text.split("\n").forEach((line, i) => {
      if (line.includes("token-ok") || /^\s*(\/\*|\*)/.test(line)) return;
      // A mask only uses a colour for its see-through, never to be seen.
      if (/mask-image/.test(line)) return;
      for (const [pattern, what] of rules) {
        if (pattern.test(line)) {
          problems.push(`${relative(root, file)}:${part.line + i}  ${what}: ${line.trim()}`);
        }
      }
    });
  }
}

if (problems.length) {
  console.error(`Token check failed: ${problems.length} values written into components`);
  for (const p of problems) console.error("  " + p);
  process.exit(1);
}
console.log("Token check passed: components use tokens for colour, corners, shadows and outlines.");
