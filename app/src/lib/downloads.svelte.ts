// Songs saved to play without the network, kept outside the screens so every row can
// show whether its song is saved.

import { t } from "./i18n.svelte";

import {
  downloadRemove,
  downloadRetry,
  downloadSpotify,
  downloadsList,
  downloadsPlay,
  downloadYouTube,
  onDownloadsChanged,
  onSavingProgress,
} from "./api";
import type { Download, SpotifySong, YouTubeAction, YouTubeSong } from "./types";

class DownloadStore {
  list = $state<Download[]>([]);
  /** Songs being saved, with how far along each is, 0 to 1, or null when unknown. */
  progress = $state<Record<string, number | null>>({});
  error = $state<string | null>(null);

  /** The download of a song, by its Melo id (`ytm:track:…` or `spotify:track:…`). */
  of(id: string): Download | undefined {
    return this.list.find((d) => d.id === id);
  }

  async refresh() {
    try {
      this.list = await downloadsList();
      for (const id of Object.keys(this.progress)) {
        if (this.of(id)?.state !== "queued") delete this.progress[id];
      }
    } catch (e) {
      this.error = t("Could not load your downloads: {error}", { error: String(e) });
    }
  }

  async connect(): Promise<() => void> {
    const unlisten = await Promise.all([
      onDownloadsChanged(() => void this.refresh()),
      onSavingProgress((p) => {
        this.progress[p.id] = p.total ? Math.min(1, p.received / p.total) : null;
      }),
    ]);
    await this.refresh();
    return () => unlisten.forEach((u) => u());
  }

  private run(work: Promise<unknown>, what: string) {
    work.catch((e) => (this.error = t("Could not {what}: {error}", { what: t(what), error: String(e) })));
  }

  youtube(songs: YouTubeSong[]) {
    this.run(downloadYouTube(songs), "save the songs");
  }

  spotify(songs: SpotifySong[]) {
    this.run(downloadSpotify(songs), "save the songs");
  }

  remove(id: string) {
    this.run(downloadRemove(id), "remove the download");
  }

  retry(id: string) {
    this.run(downloadRetry(id), "try again");
  }

  play(ids: string[], start: number, action: YouTubeAction = "play") {
    this.run(downloadsPlay(ids, start, action), "play");
  }
}

export const downloads = new DownloadStore();

export const youtubeId = (videoId: string) => `ytm:track:${videoId}`;
