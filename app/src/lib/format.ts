/** 3:07, or 1:02:03 for an hour or more. */
export function duration(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = String(total % 60).padStart(2, "0");
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${s}` : `${m}:${s}`;
}

/** "12 songs, 48 min" */
export function albumLength(tracks: number, ms: number): string {
  const songs = `${tracks} ${tracks === 1 ? "song" : "songs"}`;
  if (ms <= 0) return songs;
  if (ms < 60000) return `${songs}, ${Math.max(1, Math.round(ms / 1000))} sec`;
  const minutes = Math.round(ms / 60000);
  if (minutes >= 60) {
    const h = Math.floor(minutes / 60);
    return `${songs}, ${h} hr ${minutes % 60} min`;
  }
  return `${songs}, ${minutes} min`;
}

/** "4.2 MB" */
export function size(bytes: number): string {
  if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  if (bytes < 1024 ** 3) return `${(bytes / 1024 ** 2).toFixed(1)} MB`;
  return `${(bytes / 1024 ** 3).toFixed(2)} GB`;
}
