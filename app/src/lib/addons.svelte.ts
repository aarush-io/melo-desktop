// The listener's add-ons, kept outside the screens so Search knows whether to show them.

import { t } from "./i18n.svelte";

import { addonPlay, addonsList, onAddonsChanged } from "./api";
import type { AddonRow, AddonView, YouTubeAction } from "./types";

class AddonStore {
  list = $state<AddonView[]>([]);
  error = $state<string | null>(null);

  get anyOn(): boolean {
    return this.list.some((a) => a.enabled);
  }

  async refresh() {
    this.list = await addonsList().catch(() => this.list);
  }

  async connect(): Promise<() => void> {
    const unlisten = await onAddonsChanged(() => void this.refresh());
    await this.refresh();
    return unlisten;
  }

  play(rows: AddonRow[], action: YouTubeAction, start = 0) {
    addonPlay(rows, action, start).catch((e) => (this.error = t("Could not play: {error}", { error: String(e) })));
  }
}

export const addons = new AddonStore();
