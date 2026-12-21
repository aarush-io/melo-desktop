// The theme packs that come with the app (app/packs/*), checked when the app starts. A pack
// that does not pass is left out and named in the console; it never half-applies.

import { validatePack, type Pack } from "./pack";

const manifests = import.meta.glob("../../packs/*/manifest.json", { eager: true, import: "default" });
const tokens = import.meta.glob("../../packs/*/tokens.json", { eager: true, import: "default" });

function load(): Pack[] {
  const found: Pack[] = [];
  for (const [path, manifest] of Object.entries(manifests)) {
    const result = validatePack(manifest, tokens[path.replace("manifest.json", "tokens.json")]);
    if (result.ok && result.pack) found.push(result.pack);
    else console.warn(`Theme pack ${path} was left out:`, result.errors);
  }
  return found;
}

export const bundledPacks: Pack[] = load();

export function findPack(id: string | null | undefined): Pack | undefined {
  return id ? bundledPacks.find((p) => p.manifest.id === id) : undefined;
}
