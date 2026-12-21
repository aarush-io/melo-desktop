// The theme packs on offer: the ones that come with Melo (app/packs) and the ones installed
// from a folder. Every pack is checked before it is listed, so what Settings shows can be
// applied safely.

import { packsList, packsPick, packsRemove, packsSave } from "./api";
import { validatePack, type Pack } from "./pack";

const manifests = import.meta.glob("../../packs/*/manifest.json", { eager: true, import: "default" });
const tokens = import.meta.glob("../../packs/*/tokens.json", { eager: true, import: "default" });

function bundled(): Pack[] {
  const found: Pack[] = [];
  for (const [path, manifest] of Object.entries(manifests)) {
    const result = validatePack(manifest, tokens[path.replace("manifest.json", "tokens.json")]);
    if (result.ok && result.pack) found.push(result.pack);
    else console.warn(`Theme pack ${path} was left out:`, result.errors);
  }
  return found;
}

export interface InstallResult {
  ok: boolean;
  name?: string;
  errors: string[];
}

class PackStore {
  readonly bundled: Pack[] = bundled();
  installed = $state<Pack[]>([]);

  /** Bundled first; an installed pack cannot take a bundled pack's id. */
  get all(): Pack[] {
    return [...this.bundled, ...this.installed];
  }

  find(id: string | null | undefined): Pack | undefined {
    return id ? this.all.find((p) => p.manifest.id === id) : undefined;
  }

  isInstalled(id: string): boolean {
    return this.installed.some((p) => p.manifest.id === id);
  }

  async load(): Promise<void> {
    const raw = await packsList().catch(() => []);
    const taken = new Set(this.bundled.map((p) => p.manifest.id));
    const list: Pack[] = [];
    for (const r of raw) {
      const result = validatePack(r.manifest, r.tokens);
      if (result.ok && result.pack && !taken.has(result.pack.manifest.id)) list.push(result.pack);
    }
    this.installed = list;
  }

  /** Asks for a folder and installs the pack in it, if it passes. */
  async install(): Promise<InstallResult | null> {
    let picked;
    try {
      picked = await packsPick();
    } catch (e) {
      return { ok: false, errors: [String(e)] };
    }
    if (!picked) return null;
    const result = validatePack(picked.manifest, picked.tokens);
    if (!result.ok || !result.pack) return { ok: false, errors: result.errors };
    const pack = result.pack;
    if (this.bundled.some((p) => p.manifest.id === pack.manifest.id)) {
      return { ok: false, errors: [`"${pack.manifest.id}" is the id of a pack that comes with Melo`] };
    }
    try {
      await packsSave(pack.manifest.id, pack.manifest, pack.tokens);
    } catch (e) {
      return { ok: false, errors: [String(e)] };
    }
    await this.load();
    return { ok: true, name: pack.manifest.name, errors: [] };
  }

  async remove(id: string): Promise<void> {
    await packsRemove(id);
    await this.load();
  }
}

export const packStore = new PackStore();
