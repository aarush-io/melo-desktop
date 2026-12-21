// Checks the translation files against the English text in the source: every
// translated key must still be used, and each translation must keep the same
// {placeholders}. Run by `npm run check`.

import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../src/", import.meta.url));

function files(dir) {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return files(path);
    return /\.(svelte|ts)$/.test(name) ? [path] : [];
  });
}

const literal = String.raw`"((?:[^"\\]|\\.)*)"`;
const patterns = [
  new RegExp(String.raw`\bt\(\s*` + literal, "g"),
  new RegExp(String.raw`\b(?:label|hint|does|keys): ` + literal, "g"),
  new RegExp(String.raw`\b(?:step|load|attempt|run|accountStep)\(\s*(?:s\.service,\s*)?` + literal, "g"),
  new RegExp(String.raw`this\.run\([^;]*?,\s*` + literal + String.raw`\)`, "g"),
  new RegExp(String.raw`^\s+\w+: ` + literal + ",?$", "gm"),
];

const used = new Set();
for (const file of files(root)) {
  const text = readFileSync(file, "utf8");
  for (const pattern of patterns) {
    for (const match of text.matchAll(pattern)) used.add(JSON.parse(`"${match[1]}"`));
  }
}

const holes = (s) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(",");
let problems = 0;
const dir = join(root, "locales");
for (const name of readdirSync(dir)) {
  const table = JSON.parse(readFileSync(join(dir, name), "utf8"));
  for (const [key, value] of Object.entries(table)) {
    if (!used.has(key)) {
      console.error(`${name}: "${key}" is no longer in the source`);
      problems++;
    }
    if (holes(key) !== holes(value)) {
      console.error(`${name}: "${key}" and its translation have different placeholders`);
      problems++;
    }
  }
}
if (problems) process.exit(1);
console.log(`Locales match the source (${used.size} strings).`);
