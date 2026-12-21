// One playback clock for every scene. The app reports the position about every 100 ms; this
// gives the position now, moving smoothly between reports, so a record, an arm, reels and
// lyrics never disagree.

export interface Clock {
  /** Tells the clock what the player last said. */
  sync(positionMs: number, playing: boolean): void;
  /** The song position right now, in ms. */
  now(): number;
}

export function createClock(time: () => number = () => performance.now()): Clock {
  let base = 0;
  let at = time();
  let playing = false;
  return {
    sync(positionMs, isPlaying) {
      base = positionMs;
      at = time();
      playing = isPlaying;
    },
    now() {
      return playing ? base + (time() - at) : base;
    },
  };
}
