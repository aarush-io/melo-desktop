// Trying again by itself after the network was away: a laptop waking up, Wi-Fi that joins
// late. Waits longer each time, and tries soon after the system says it is online again.

/** Whether an error from the app means the service could not be reached at all. */
export const unreachable = (error: unknown) => /could(n't| not) reach/i.test(String(error));

const FIRST_MS = 2_000;
const LONGEST_MS = 30_000;

export class Reconnect {
  private timer: ReturnType<typeof setTimeout> | undefined;
  private tries = 0;
  private readonly online = () => this.after(1_000);

  constructor(private readonly run: () => void) {}

  /** The last try failed: arranges the next one. */
  wait() {
    window.addEventListener("online", this.online);
    this.after(Math.min(LONGEST_MS, FIRST_MS * 2 ** this.tries++));
  }

  /** It worked, or nobody needs it any more. */
  stop() {
    this.tries = 0;
    clearTimeout(this.timer);
    window.removeEventListener("online", this.online);
  }

  private after(ms: number) {
    clearTimeout(this.timer);
    this.timer = setTimeout(this.run, ms);
  }
}
