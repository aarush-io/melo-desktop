// Where the user is in the app, and Back and Forward through where they have been, as in a
// web browser. A place is the screen picked in the sidebar plus the pages opened on top of
// it (YouTube Music pages, or a Spotify playlist).

import { spotify } from "./spotify.svelte";
import { settingsDialog } from "./settings-dialog.svelte";
import { youtube } from "./youtube.svelte";
import type { YouTubeBrowse } from "./types";
import { withTransition } from "./motion";

export type Screen = "home" | "search" | "library" | "together" | "settings";

interface Place {
  screen: Screen;
  pages: YouTubeBrowse[];
  spotify: typeof spotify.open;
}

/** How many places Back remembers. */
const LIMIT = 100;

function key(place: Place): string {
  return [
    place.screen,
    ...place.pages.map((p) => `${p.browse_id}?${p.params ?? ""}`),
    place.spotify?.playlist.uri ?? "",
  ].join("|");
}

class Nav {
  screen = $state<Screen>("home");
  private backStack = $state<Place[]>([]);
  private forwardStack = $state<Place[]>([]);
  private current: Place | null = null;
  /** Set while Back or Forward puts a place back, so that isn't recorded as a new visit. */
  private restoring = false;

  get canGoBack(): boolean {
    return this.backStack.length > 0;
  }

  get canGoForward(): boolean {
    return this.forwardStack.length > 0;
  }

  /** Opens a screen from the sidebar, closing any pages open on the one before. */
  go(screen: Screen) {
    // Settings pops out over the screen showing, so it is not a place to go back to.
    if (screen === "settings") {
      settingsDialog.show();
      return;
    }
    if (screen === this.screen && !youtube.pages.length && !spotify.open) return;
    withTransition(() => {
      youtube.closePages();
      spotify.close();
      this.screen = screen;
    }, "screen");
  }

  /** The place on screen now. Reading it inside an effect tracks every part of it. */
  here(): Place {
    return {
      screen: this.screen,
      pages: $state.snapshot(youtube.pages) as YouTubeBrowse[],
      spotify: spotify.open ? ($state.snapshot(spotify.open) as typeof spotify.open) : null,
    };
  }

  /** Called whenever the place on screen changes; a new place starts a fresh Forward. */
  record(place: Place) {
    if (this.restoring) {
      this.restoring = false;
      this.current = place;
      return;
    }
    if (this.current && key(this.current) !== key(place)) {
      this.backStack = [...this.backStack.slice(-(LIMIT - 1)), this.current];
      this.forwardStack = [];
    }
    this.current = place;
  }

  back() {
    const to = this.backStack.at(-1);
    if (!to || !this.current) return;
    this.backStack = this.backStack.slice(0, -1);
    this.forwardStack = [...this.forwardStack, this.current];
    withTransition(() => this.restore(to), "back");
  }

  forward() {
    const to = this.forwardStack.at(-1);
    if (!to || !this.current) return;
    this.forwardStack = this.forwardStack.slice(0, -1);
    this.backStack = [...this.backStack, this.current];
    withTransition(() => this.restore(to), "screen");
  }

  private restore(place: Place) {
    this.restoring = key(place) !== key(this.here());
    this.screen = place.screen;
    youtube.pages = place.pages;
    spotify.open = place.spotify;
    if (!this.restoring) this.current = place;
  }
}

export const nav = new Nav();
