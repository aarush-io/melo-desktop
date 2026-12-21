// The theme packs on offer: the ones that come with Melo (app/packs) and the ones installed
// from a folder. Every pack is checked before it is listed, so what Settings shows can be
// applied safely.

import { packsList, packsPick, packsRemove, packsSave, storeFetch } from "./api";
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

/** A pack the store offers, and what installing it would mean here. */
export interface StoreEntry {
  pack: Pack;
  /** "new" when it is not installed, "update" when the store has a later version. */
  status: "new" | "update" | "installed";
}

const newer = (a: string, b: string): boolean => {
  const [x, y] = [a, b].map((v) => v.split(".").map(Number));
  for (let i = 0; i < 3; i++) if ((x![i] ?? 0) !== (y![i] ?? 0)) return (x![i] ?? 0) > (y![i] ?? 0);
  return false;
};

class PackStore {
  readonly bundled: Pack[] = bundled();
  installed = $state<Pack[]>([]);
  /** The store's packs, checked, from the last time it was opened. */
  catalog = $state<Pack[]>([]);
  catalogState = $state<"idle" | "loading" | "ready" | "failed">("idle");
  /** True when the catalog shown is a kept copy because the network failed. */
  catalogCached = $state(false);
  catalogError = $state("");

  /** Bundled first; an installed pack cannot take a bundled pack's id. */
  get all(): Pack[] {
    return [...this.bundled, ...this.installed];
  }

  find(id: string | null | undefined): Pack | undefined {
    return id ? this.all.find((p) => p.manifest.id === id) : undefined;
  }

  /** Every pack whose look can be drawn: the ones in use and the ones the store shows. */
  get previewable(): Pack[] {
    const have = new Set(this.all.map((p) => p.manifest.id));
    return [...this.all, ...this.catalog.filter((p) => !have.has(p.manifest.id))];
  }

  /** What the store offers, with what installing each would do. Packs that ship with Melo are
   * left out, and so is one with the id of a bundled pack. */
  get offers(): StoreEntry[] {
    const bundled = new Set(this.bundled.map((p) => p.manifest.id));
    return this.catalog
      .filter((p) => !bundled.has(p.manifest.id))
      .map((pack) => {
        const have = this.installed.find((p) => p.manifest.id === pack.manifest.id);
        const status = !have ? "new" : newer(pack.manifest.version, have.manifest.version) ? "update" : "installed";
        return { pack, status };
      });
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

  /** Reads the catalog. A pack in it that fails the checks is left out, as it would be if it
   * were installed from a folder. */
  async browse(): Promise<void> {
    this.catalogState = "loading";
    this.catalogError = "";
    try {
      const { registry, cached } = await storeFetch();
      const entries = (registry as { packs?: unknown })?.packs;
      const list: Pack[] = [];
      const seen = new Set<string>();
      if (Array.isArray(entries)) {
        for (const e of entries.slice(0, 200)) {
          const result = validatePack(e?.manifest, e?.tokens);
          if (!result.ok || !result.pack || seen.has(result.pack.manifest.id)) continue;
          seen.add(result.pack.manifest.id);
          list.push(result.pack);
        }
      }
      this.catalog = list;
      this.catalogCached = cached;
      this.catalogState = "ready";
    } catch (e) {
      this.catalogError = String(e);
      this.catalogState = "failed";
    }
  }

  /** Installs (or updates) a pack from the catalog. It has been checked once already, and
   * is checked again here, so what is saved is always what the loader accepts. */
  async installFromStore(id: string): Promise<InstallResult> {
    const found = this.catalog.find((p) => p.manifest.id === id);
    if (!found) return { ok: false, errors: ["that theme is no longer in the store"] };
    const result = validatePack(found.manifest, found.tokens);
    if (!result.ok || !result.pack) return { ok: false, errors: result.errors };
    try {
      await packsSave(id, result.pack.manifest, result.pack.tokens);
    } catch (e) {
      return { ok: false, errors: [String(e)] };
    }
    await this.load();
    return { ok: true, name: result.pack.manifest.name, errors: [] };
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
