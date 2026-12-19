// Equalizer presets and labels. Gains are in tenths of a dB, as settings keep them.

export const eqBands = ["32", "64", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];

/** How far a band or the preamp can go either way, in tenths of a dB. */
export const eqLimit = 120;

export const eqPresets: { id: string; label: string; bands: number[] }[] = [
  { id: "flat", label: "Flat", bands: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0] },
  { id: "bass", label: "Bass boost", bands: [60, 50, 35, 15, 0, 0, 0, 0, 0, 0] },
  { id: "bass_cut", label: "Less bass", bands: [-60, -45, -30, -15, 0, 0, 0, 0, 0, 0] },
  { id: "treble", label: "Treble boost", bands: [0, 0, 0, 0, 0, 10, 25, 40, 50, 60] },
  { id: "vocal", label: "Vocal", bands: [-20, -20, -10, 10, 30, 35, 30, 15, 0, -10] },
  { id: "loudness", label: "Loudness", bands: [50, 35, 0, 0, -15, 0, 0, 0, 35, 45] },
  { id: "pop", label: "Pop", bands: [-10, 0, 20, 35, 40, 25, 0, -10, -10, -10] },
  { id: "rock", label: "Rock", bands: [45, 30, 15, -10, -20, -5, 15, 30, 40, 45] },
  { id: "hip_hop", label: "Hip-hop", bands: [50, 40, 15, 25, -10, -10, 10, -5, 15, 25] },
  { id: "electronic", label: "Electronic", bands: [40, 35, 10, 0, -20, 15, 5, 10, 35, 45] },
  { id: "jazz", label: "Jazz", bands: [30, 20, 10, 15, -15, -15, 0, 10, 20, 30] },
  { id: "classical", label: "Classical", bands: [40, 30, 20, 15, -10, -10, 0, 15, 25, 35] },
  { id: "acoustic", label: "Acoustic", bands: [40, 35, 25, 10, 15, 15, 25, 30, 25, 15] },
];

/** A preset's own preamp: enough cut that its loudest band can't clip, in tenths of a dB. */
export function presetPreamp(bands: number[]): number {
  return -Math.max(0, ...bands);
}

/** "+3.5 dB", "0 dB", "−2 dB". */
export function decibels(tenths: number): string {
  if (tenths === 0) return "0 dB";
  const value = Math.abs(tenths) / 10;
  return `${tenths > 0 ? "+" : "−"}${Number.isInteger(value) ? value : value.toFixed(1)} dB`;
}
