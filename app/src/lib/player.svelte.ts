// The player as the UI sees it: kept up to date from the Rust side's events.

import {
  onPlayerPosition,
  onPlayerQueue,
  onPlayerState,
  onSimilarSongs,
  playerQueue,
  playerState,
  similarSongs,
} from "./api";
import { emptyPlayerState, type PlayerState, type QueueView, type SimilarView } from "./types";

class PlayerStore {
  state = $state<PlayerState>({ ...emptyPlayerState });
  /** Replaced whole when it changes; it can hold thousands of songs. */
  queue = $state.raw<QueueView>({ tracks: [], own: 0, index: null });
  similar = $state<SimilarView>({ status: "waiting", like: null });
  /** Set while the user drags the seek bar, so position updates don't fight them. */
  seeking = $state(false);

  async connect(): Promise<() => void> {
    const unlisten = await Promise.all([
      onPlayerState((s) => {
        const position = this.seeking ? this.state.position_ms : s.position_ms;
        this.state = { ...s, position_ms: position };
        // The queue itself is only sent when it changes; moving on to the next song
        // changes just the state, which carries the queue's place.
        if (s.queue_len === this.queue.tracks.length && s.queue_index !== this.queue.index) {
          this.queue = { ...this.queue, index: s.queue_index };
        }
      }),
      onPlayerQueue((q) => (this.queue = q)),
      onSimilarSongs((s) => (this.similar = s)),
      onPlayerPosition((ms) => {
        if (!this.seeking) this.state.position_ms = ms;
      }),
    ]);
    [this.state, this.queue, this.similar] = await Promise.all([
      playerState(),
      playerQueue(),
      similarSongs(),
    ]);
    return () => unlisten.forEach((u) => u());
  }
}

export const playerStore = new PlayerStore();
