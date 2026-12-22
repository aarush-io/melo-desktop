// Every label in the Settings search index must still be a label in Settings, so search never
// points at a row that is gone. Run by `npm run check`.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const read = (p) => readFileSync(fileURLToPath(new URL(p, import.meta.url)), "utf8");
const index = read("../src/lib/settings-index.ts");
const settings = read("../src/screens/Settings.svelte");
const labels = [...index.matchAll(/label: "([^"]+)"/g)].map((m) => m[1]);
const missing = labels.filter((l) => !settings.includes(`"${l}"`));
if (missing.length) {
  console.error(`Settings search points at rows that are not in Settings:\n  ${missing.join("\n  ")}`);
  process.exit(1);
}
console.log(`Settings search index matches Settings (${labels.length} rows).`);
