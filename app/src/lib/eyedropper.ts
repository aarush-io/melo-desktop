// Whether the eyedropper is picking a colour from the screen. The pick is a click, which may
// also reach the page under it: dialogs that close on a click outside wait until it is over.

let until = 0;
let open = false;

export function eyedropperStarted(): void {
  open = true;
}

export function eyedropperEnded(): void {
  open = false;
  // The click that picked can arrive just after the eyedropper answers.
  until = performance.now() + 400;
}

/** True while picking, and for a moment after. */
export function eyedropperBusy(): boolean {
  return open || performance.now() < until;
}
