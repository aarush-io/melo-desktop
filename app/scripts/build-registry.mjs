// Builds themes/registry.json, the one file the store reads, from the pack folders in
// themes/. The app fetches this file, so a pack only reaches the store through a change to
// it. `node scripts/build-registry.mjs` writes it; `--check` (run by `npm run check`) fails
// if it is out of date or a pack is not valid, so a pull request cannot forget to update it.

import { readdirSync, readFileSync, writeFileSync, existsSync, statSync } from "node:fs";
import { fileURLToPath } from "node:url";
import ts from "typescript";

const source = readFileSync(fileURLToPath(new URL("../src/lib/pack.ts", import.meta.url)), "utf8");
const packLib = await import(
  "data:text/javascript;base64," +
    Buffer.from(ts.transpileModule(source, { compilerOptions: { module: "ES2022", target: "ES2022" } }).outputText).toString("base64")
);

const root = fileURLToPath(new URL("../../themes/", import.meta.url));
const MAX_PACK_BYTES = 64 * 1024;
const errors = [];
const packs = [];

const dirs = existsSync(root) ? readdirSync(root, { withFileTypes: true }).filter((d) => d.isDirectory()).map((d) => d.name).sort() : [];
for (const name of dirs) {
  const read = (file) => {
    try {
      return JSON.parse(readFileSync(root + name + "/" + file, "utf8"));
    } catch (e) {
      errors.push(`${name}/${file}: ${e.message}`);
      return null;
    }
  };
  const manifest = read("manifest.json");
  const tokens = read("tokens.json");
  if (!manifest || !tokens) continue;
  const result = packLib.validatePack(manifest, tokens);
  if (!result.ok) {
    for (const e of result.errors) errors.push(`${name}: ${e}`);
    continue;
  }
  if (manifest.id !== name) errors.push(`${name}: id must match the folder name`);
  if (statSync(root + name + "/tokens.json").size > MAX_PACK_BYTES) errors.push(`${name}: tokens.json is over ${MAX_PACK_BYTES / 1024} KB`);
  packs.push({ manifest: result.pack.manifest, tokens: result.pack.tokens });
}

const text = JSON.stringify({ version: 1, packs }, null, 2) + "\n";
const file = root + "registry.json";

if (process.argv.includes("--check")) {
  if (!existsSync(file) || readFileSync(file, "utf8").replace(/\r\n/g, "\n") !== text) {
    errors.push("themes/registry.json is out of date: run `node scripts/build-registry.mjs` in app/ and commit it");
  }
  if (errors.length) {
    console.error(errors.map((e) => "  " + e).join("\n"));
    process.exit(1);
  }
  console.log(`Theme registry is up to date: ${packs.length} pack(s).`);
} else {
  if (errors.length) {
    console.error(errors.map((e) => "  " + e).join("\n"));
    process.exit(1);
  }
  writeFileSync(file, text);
  console.log(`Wrote themes/registry.json with ${packs.length} pack(s).`);
}
