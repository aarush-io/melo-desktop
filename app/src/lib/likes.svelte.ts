// Which songs the YouTube Music account likes. One place holds it, so every heart for a song
// agrees. A change shows at once; if YouTube Music doesn't take it, it goes back and a note
// says why.

import { onSongsRead, onYouTubeLike, youtubeLike, youtubeLiked, youtubeSignIn } from "./api";
import { t } from "./i18n.svelte";
import type { MenuEntry } from "./menu.svelte";
import { notes } from "./notes.svelte";
import type { LikeAnswer, Track, YouTubeItem, YouTubeMore, YouTubePage } from "./types";
import { youtube } from "./youtube.svelte";

export interface Likeable {
  /** Its YouTube video id. */
  id: string;
  title: string;
}

interface Waiting {
  title: string;
  before: boolean;
  wanted: boolean;
  /** The note that says it was removed, which a failure takes back. */
  note: number | null;
}

/** A YouTube Music song that can be liked, or null for one from anywhere else. */
export function likeable(track: Track | null | undefined): Likeable | null {
  if (!track?.video_id || track.spotify_uri || track.addon) return null;
  return { id: track.video_id, title: track.title };
}

class LikeStore {
  /** What is known, by video id. */
  known = $state<Record<string, boolean>>({});
  /** Offline mode is on, or there is no network. */
  offline = $state(false);
  /** The song whose heart was clicked while signed out: the offer to sign in is open. */
  asking = $state<Likeable | null>(null);
  /** What the offer leads to once signed in, when that isn't liking the song. */
  then = $state<(() => void) | null>(null);
  private waiting = new Map<string, Waiting>();
  private changedAt = new Map<string, number>();

  /** Whether a song is liked. `said` is what its own page said, for one not known here. */
  of(id: string, said?: boolean | null): boolean {
    return youtube.session.signed_in && (this.known[id] ?? said ?? false);
  }

  /** Why a song's heart is dimmed, or null when it works. */
  why(song: Likeable | null): string | null {
    if (!song) return t("Likes work for YouTube Music songs");
    if (this.offline) return t("Likes need the network");
    return null;
  }

  /** Takes in what a page or a list says. `asked` is when it was asked for, so an answer from
   * before a change here doesn't undo it. */
  learn(page: YouTubePage | YouTubeMore, asked: number) {
    const read = (items: YouTubeItem[]) => {
      for (const item of items) {
        if (item.type !== "song" || item.liked == null) continue;
        this.know(item.video_id, item.liked, asked);
      }
    };
    for (const shelf of page.shelves) read(shelf.items);
    if ("items" in page) read(page.items);
  }

  private know(id: string, liked: boolean, asked: number) {
    if (this.waiting.has(id) || (this.changedAt.get(id) ?? 0) > asked) return;
    if (this.known[id] !== liked) this.known[id] = liked;
  }

  /** Asks about a song that came without saying, such as one in a restored queue. */
  async look(id: string) {
    if (!youtube.session.signed_in || this.offline || id in this.known) return;
    const asked = Date.now();
    const account = youtube.accountChanges;
    const liked = await youtubeLiked(id).catch(() => null);
    if (liked != null && account === youtube.accountChanges) this.know(id, liked, asked);
  }

  toggle(song: Likeable | null, said?: boolean | null) {
    const why = this.why(song);
    if (!song || why) {
      if (why) notes.show(why);
      return;
    }
    if (!youtube.session.signed_in) {
      this.ask(song);
      return;
    }
    this.set(song, !this.of(song.id, said));
  }

  /** Offers to sign in, to like the song or to do `then`. */
  ask(song: Likeable, then: (() => void) | null = null) {
    this.then = then;
    this.asking = song;
  }

  set(song: Likeable, liked: boolean, note: number | null = null) {
    const before = this.waiting.get(song.id)?.before ?? !liked;
    this.waiting.set(song.id, { title: song.title, before, wanted: liked, note });
    this.changedAt.set(song.id, Date.now());
    this.known[song.id] = liked;
    youtubeLike(song.id, liked).catch(() =>
      this.answered({ video_id: song.id, wanted: liked, liked: null, problem: "no_answer" }),
    );
  }

  /** Takes a song out of the liked songs from a list of them, where its row closes. */
  removeWithUndo(song: Likeable) {
    const note = notes.show(t("Removed “{title}” from Liked songs.", { title: song.title }), {
      undo: () => this.set(song, true),
    });
    this.set(song, false, note);
  }

  private answered(answer: LikeAnswer) {
    const sent = this.waiting.get(answer.video_id);
    if (!sent) return;
    // The answer to an earlier change: the one that counts is still to come.
    if (answer.wanted !== sent.wanted) {
      sent.before = answer.liked ?? sent.before;
      return;
    }
    this.waiting.delete(answer.video_id);
    this.changedAt.set(answer.video_id, Date.now());
    if (!answer.problem) return;
    if (sent.note !== null) notes.close(sent.note);
    this.known[answer.video_id] = answer.liked ?? sent.before;
    const why = {
      no_answer: t("YouTube Music didn't answer."),
      signed_out: t("Your sign-in has ended. Sign in to YouTube Music again."),
      refused: t("YouTube Music said no."),
    }[answer.problem];
    const what = sent.wanted ? t("Couldn't save your like.") : t("Couldn't take your like away.");
    const song = { id: answer.video_id, title: sent.title };
    notes.show(`${what} ${why}`, {
      error: true,
      again: answer.problem === "signed_out" ? () => void this.signIn() : () => this.set(song, sent.wanted),
    });
  }

  async signIn() {
    try {
      await youtubeSignIn();
    } catch (e) {
      youtube.error = t("Could not open the sign-in window: {error}", { error: String(e) });
    }
  }

  /** The account changed: what was known belonged to the old one. */
  private accountChanged() {
    this.known = {};
    this.waiting.clear();
    const song = this.asking;
    if (song && youtube.session.signed_in) {
      this.asking = null;
      if (this.then) return this.then();
      this.set(song, true);
      notes.show(t("Saved “{title}” to your Liked songs.", { title: song.title }));
    }
  }

  /** The menu entry for a song. */
  entry(song: Likeable | null, said?: boolean | null): MenuEntry {
    const liked = song ? this.of(song.id, said) : false;
    return {
      label: liked ? t("Remove from Liked songs") : t("Like"),
      icon: "heart",
      full: liked,
      divider: true,
      dimmed: this.why(song) ?? undefined,
      run: () => this.toggle(song, said),
    };
  }

  async connect(): Promise<() => void> {
    youtube.onaccount.push(() => this.accountChanged());
    onSongsRead((found, asked) => this.learn(found, asked));
    return onYouTubeLike((answer) => this.answered(answer));
  }
}

export const likes = new LikeStore();
