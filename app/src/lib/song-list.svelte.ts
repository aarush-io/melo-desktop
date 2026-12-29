// A long list of songs, such as a playlist: loaded part by part, searched, sorted and played.
// YouTube Music's, Spotify's and the computer's own lists all work through this.

import { t } from "./i18n.svelte";
import { player } from "./api";

export type SortBy = "title" | "artist" | "album" | "length";
export interface Sort {
  by: SortBy;
  down: boolean;
}

/** What a song is found and sorted by. */
export interface Fields {
  title: string;
  artist: string;
  album: string | null;
  ms: number | null;
}

/** Some songs of a list, and how to get the ones after them, if there are any. */
export interface Part<T> {
  items: T[];
  next: (() => Promise<Part<T>>) | null;
}

interface Options<T> {
  /** Under which its order is remembered. */
  id: string;
  first: Part<T>;
  /** How many songs the service says there are. */
  total?: number | null;
  fields: (item: T) => Fields;
  /** Songs left out, such as ones just removed. */
  hidden?: (item: T) => boolean;
  /** Plays songs from `start`. Gives the queue they are in, for `rest`. */
  play: (items: T[], start: number, add: boolean) => Promise<number | null>;
  /** Adds more to that queue. False when it is gone. */
  rest?: (queue: number, items: T[]) => Promise<boolean>;
}

/** Songs added to the queue at a time while the rest of a list loads. */
const REST = 1000;
const KEY = "melo.sorts";
const REMEMBERED = 200;

type Sorts = Record<string, Sort>;

function sorts(): Sorts {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? "{}") as Sorts;
  } catch {
    return {};
  }
}

function remember(id: string, sort: Sort | null) {
  const { [id]: _old, ...others } = sorts();
  const entries = Object.entries(others).slice(-REMEMBERED + 1);
  if (sort) entries.push([id, sort]);
  try {
    localStorage.setItem(KEY, JSON.stringify(Object.fromEntries(entries)));
  } catch {
    // No room, or not allowed: the order lasts until the list is closed.
  }
}

/** Letters as they are compared: without case or accents. */
const plain = (s: string) => s.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase();
const letters = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

export class SongList<T extends object> {
  /** What has loaded, in the list's own order. */
  items = $state.raw<T[]>([]);
  loading = $state(false);
  /** Why loading stopped part way. */
  error = $state<string | null>(null);
  query = $state("");
  sort = $state<Sort | null>(null);
  private next = $state.raw<Part<T>["next"]>(null);
  private readonly options: Options<T>;
  /** The queue that gets the rest as it loads, and how many songs it has been given. */
  private feeding: { queue: number; given: number } | null = null;
  private whole = false;
  private closed = false;
  private words = new WeakMap<T, string>();

  constructor(options: Options<T>) {
    this.options = options;
    this.items = options.first.items;
    this.next = options.first.next;
    const saved = sorts()[options.id];
    if (saved) {
      this.sort = saved;
      void this.load();
    }
  }

  /** Everything has loaded. */
  get done(): boolean {
    return this.next === null;
  }

  /** How many songs there are, as far as is known. */
  get total(): number {
    return this.done ? this.items.length : Math.max(this.options.total ?? 0, this.items.length);
  }

  /** A sort is waiting for the rest of the list. */
  get waiting(): boolean {
    return this.sort !== null && !this.done;
  }

  /** The songs there are, in the list's own order. */
  private readonly there = $derived.by(() => {
    const hidden = this.options.hidden;
    return hidden ? this.items.filter((i) => !hidden(i)) : this.items;
  });

  private readonly ordered = $derived.by(() => {
    const sort = this.sort;
    // Half a list sorted would mislead, so the old order stays until all of it is here.
    if (!sort || !this.done) return this.there;
    const keyed = this.there.map((item) => ({ item, f: this.options.fields(item) }));
    const way = sort.down ? -1 : 1;
    keyed.sort((a, b) => {
      if (sort.by === "length") return way * ((a.f.ms ?? 0) - (b.f.ms ?? 0));
      const [x, y] = [a.f[sort.by] ?? "", b.f[sort.by] ?? ""];
      // Songs without one come last either way.
      if (!x || !y) return x ? -1 : y ? 1 : 0;
      return way * letters.compare(x, y);
    });
    return keyed.map((k) => k.item);
  });

  /** The songs as shown: those found, in the order chosen. */
  readonly shown = $derived.by(() => {
    const asked = plain(this.query).split(/\s+/).filter(Boolean);
    if (asked.length === 0) return this.ordered;
    return this.ordered.filter((item) => {
      const words = this.wordsOf(item);
      return asked.every((w) => words.includes(w));
    });
  });

  private wordsOf(item: T): string {
    let words = this.words.get(item);
    if (words === undefined) {
      const f = this.options.fields(item);
      words = plain(`${f.title} ${f.artist} ${f.album ?? ""}`);
      this.words.set(item, words);
    }
    return words;
  }

  find(query: string) {
    this.query = query;
    if (query.trim()) void this.load();
  }

  /** Sorts, or the other way round when picked again; null is the list's own order. */
  order(by: SortBy | null) {
    this.sort = by === null ? null : { by, down: this.sort?.by === by && !this.sort.down };
    remember(this.options.id, this.sort);
    if (this.sort) void this.load();
  }

  /** Loads the next part, and goes on for as long as something needs the rest. */
  async load() {
    if (this.loading || !this.next) return;
    this.loading = true;
    this.error = null;
    try {
      do {
        const part: Part<T> = await this.next();
        this.items = [...this.items, ...part.items];
        this.next = part.next;
        await this.feed();
      } while (this.next && this.needed());
    } catch (e) {
      this.error = String(e);
      await this.feed(true).catch(() => {});
    } finally {
      this.loading = false;
    }
  }

  private needed(): boolean {
    if (this.feeding) return true;
    return !this.closed && (this.whole || this.sort !== null || this.query.trim() !== "");
  }

  /** Every song, once they have all loaded; what there is, if that fails. */
  async all(): Promise<T[]> {
    this.whole = true;
    await this.load();
    while (this.loading) await new Promise((r) => setTimeout(r, 100));
    this.whole = false;
    return this.there;
  }

  /** The list isn't on screen any more. A queue it feeds still gets the rest. */
  close() {
    this.closed = true;
  }

  private async feed(now = false) {
    const f = this.feeding;
    if (!f || !this.options.rest) return;
    const waiting = this.items.slice(f.given);
    if (waiting.length < REST && this.next && !now) return;
    f.given = this.items.length;
    const hidden = this.options.hidden;
    const there = await this.options.rest(f.queue, hidden ? waiting.filter((i) => !hidden(i)) : waiting);
    if (this.feeding === f && (!there || !this.next)) this.feeding = null;
  }

  /** Plays the songs shown, from the one at `start`. */
  async playFrom(start: number) {
    // Found or sorted songs play exactly as shown. Otherwise the rest of the list follows.
    const exact = this.query.trim() !== "" || (this.sort !== null && this.done);
    await this.hand(this.shown, start, !exact, false);
  }

  /** Plays the songs shown in the order shown, or mixed. */
  async playShown(shuffle: boolean) {
    await player.setShuffle(shuffle);
    const songs = this.shown;
    await this.hand(songs, shuffle ? Math.floor(Math.random() * songs.length) : 0, false, false);
  }

  /** Plays the whole list, whatever is found or sorted; or adds it to the queue. */
  async playAll(how: "play" | "shuffle" | "enqueue") {
    if (how === "shuffle") await player.setShuffle(true);
    const songs = this.there;
    await this.hand(songs, how === "shuffle" ? Math.floor(Math.random() * songs.length) : 0, true, how === "enqueue");
  }

  private async hand(songs: T[], start: number, more: boolean, add: boolean) {
    if (songs.length === 0) return;
    const given = this.items.length;
    const queue = await this.options.play(songs, start, add);
    this.feeding = more && queue !== null && (this.next || this.items.length > given) ? { queue, given } : null;
    if (!this.feeding) return;
    if (this.next) void this.load();
    else await this.feed(true);
  }
}

export const sortNames: Record<SortBy, () => string> = {
  title: () => t("Title"),
  artist: () => t("Artist"),
  album: () => t("Album"),
  length: () => t("Length"),
};

/** The find box on screen, for the Ctrl+Shift+F key. */
let finder: (() => void) | null = null;
export function offerFind(focus: () => void): () => void {
  finder = focus;
  return () => {
    if (finder === focus) finder = null;
  };
}
/** Goes to the find box on screen. False when there is none. */
export function findHere(): boolean {
  finder?.();
  return finder !== null;
}
