// The account's own YouTube Music playlists: adding songs, taking them out, and making,
// renaming and deleting playlists. A removal waits a few seconds, for as long as its note with
// Undo is up, before YouTube Music is told; the app keeps it, so quitting still sends it.

import {
  accountProblem,
  onPlaylistRemoval,
  playlistAdd,
  playlistCreate,
  playlistDelete,
  playlistHoldRemoval,
  playlistKeep,
  playlistRemove,
  playlistRename,
  playlistSendRemoval,
} from "./api";
import { t } from "./i18n.svelte";
import { likes, type Likeable } from "./likes.svelte";
import type { MenuEntry } from "./menu.svelte";
import { notes } from "./notes.svelte";
import { pinStore } from "./pins.svelte";
import type { AccountProblem, PlaylistEntry, RemovalNews, YouTubePrivacy } from "./types";
import { pages, youtube } from "./youtube.svelte";

/** A playlist by its id, such as PL…, and the page it opens. */
export interface OwnPlaylist {
  id: string;
  title: string;
}

export const pageOf = (playlistId: string) => ({ browse_id: `VL${playlistId}`, params: null });

/** The playlist a page shows, or null for another kind of page. */
export function playlistOf(browseId: string): string | null {
  return browseId.startsWith("VL") ? browseId.slice(2) : null;
}

/** Why a change didn't go through, in words. */
export function because(problem: AccountProblem): string {
  return {
    no_answer: t("YouTube Music didn't answer."),
    signed_out: t("Your sign-in has ended. Sign in to YouTube Music again."),
    refused: t("YouTube Music said no."),
  }[problem];
}

type Removed = { title: string; note: number | null };

class PlaylistStore {
  /** The song being added: the "Add to playlist" box is open. */
  picking = $state<Likeable | null>(null);
  /** The "New playlist" box is open, on its own, from the Library. */
  creating = $state(false);
  /** The playlist whose name is being changed on its page. */
  renaming = $state<string | null>(null);
  /** The playlist being asked about before it is deleted. */
  deleting = $state<OwnPlaylist | null>(null);
  /** Rows left out of their playlists, by their own ids. */
  private gone = $state<Record<string, true>>({});
  /** Names changed here, by playlist id, for pages and tiles read before that. */
  private names = $state<Record<string, string>>({});
  private deleted = $state<Record<string, true>>({});
  /** How often a page's playlist was changed here, by browse id, so an open page reads again. */
  changes = $state<Record<string, number>>({});
  private removed = new Map<string, Removed>();

  isGone(setVideoId: string | null): boolean {
    return setVideoId !== null && setVideoId in this.gone;
  }

  isDeleted(browseId: string): boolean {
    return browseId in this.deleted;
  }

  name(browseId: string, title: string): string {
    return this.names[browseId] ?? title;
  }

  /** Why a song can't be added to a playlist, or null when it can. */
  why(song: Likeable | null): string | null {
    if (!song) return t("Playlists take YouTube Music songs");
    if (likes.offline) return t("Playlists need the network");
    return null;
  }

  /** The menu entry for a song. */
  entry(song: Likeable | null): MenuEntry {
    return {
      label: t("Add to playlist…"),
      icon: "library",
      dimmed: this.why(song) ?? undefined,
      run: () => this.pick(song),
    };
  }

  pick(song: Likeable | null) {
    const why = this.why(song);
    if (!song || why) {
      if (why) notes.show(why);
    } else if (!youtube.session.signed_in) {
      likes.ask(song, () => (this.picking = song));
    } else {
      this.picking = song;
    }
  }

  private changed(...browseIds: string[]) {
    for (const id of browseIds) this.changes[id] = (this.changes[id] ?? 0) + 1;
  }

  /** Adds a song. True once YouTube Music has it. */
  async add(song: Likeable, to: OwnPlaylist): Promise<boolean> {
    let row: string | null;
    try {
      row = await playlistAdd(to.id, song.id);
    } catch (e) {
      notes.show(
        `${t("Couldn't add “{title}” to {playlist}.", { title: song.title, playlist: to.title })} ${because(accountProblem(e))}`,
        { error: true, again: () => void this.add(song, to) },
      );
      return false;
    }
    this.changed(pageOf(to.id).browse_id, pages.playlists.browse_id);
    this.addedNote(song, to, row);
    return true;
  }

  private addedNote(song: Likeable, to: OwnPlaylist, row: string | null) {
    notes.show(t("Added “{title}” to {playlist}.", { title: song.title, playlist: to.title }), {
      open: () => youtube.open(pageOf(to.id)),
      // Without the new row's id there is no telling it from another copy of the song.
      undo: row
        ? () => {
            const entry = { playlist_id: to.id, video_id: song.id, set_video_id: row };
            this.gone[row] = true;
            this.removed.set(row, { title: song.title, note: null });
            void playlistRemove(entry);
          }
        : undefined,
    });
  }

  /** Makes a playlist. Gives why it failed, or null when it is there. */
  async create(name: string, privacy: YouTubePrivacy, song: Likeable | null): Promise<string | null> {
    try {
      const made = await playlistCreate(name, privacy, song?.id ?? null);
      const list = { id: made.playlist_id, title: name };
      this.changed(pages.playlists.browse_id);
      if (song && made.added) this.addedNote(song, list, null);
      else if (song) {
        notes.show(t("Made {playlist}, but “{title}” wasn't added.", { playlist: name, title: song.title }), {
          error: true,
          again: () => void this.add(song, list),
        });
      } else {
        notes.show(t("Made {playlist}.", { playlist: name }), { open: () => youtube.open(pageOf(list.id)) });
      }
      return null;
    } catch (e) {
      const problem = accountProblem(e);
      return problem === "no_answer"
        ? t("YouTube Music didn't answer. Look for the playlist in your library before you make it again.")
        : because(problem);
    }
  }

  /** Takes a row out of its playlist. YouTube Music hears of it once the note goes away. */
  remove(playlistId: string, song: { video_id: string; set_video_id: string | null; title: string }) {
    if (!song.set_video_id) return;
    const id = song.set_video_id;
    const entry: PlaylistEntry = { playlist_id: playlistId, video_id: song.video_id, set_video_id: id };
    this.gone[id] = true;
    void playlistHoldRemoval(entry);
    const note = notes.show(t("Removed “{title}”.", { title: song.title }), {
      undo: () => void this.keep(entry),
      onclose: () => void playlistSendRemoval(entry),
    });
    this.removed.set(id, { title: song.title, note });
  }

  private async keep(entry: PlaylistEntry) {
    if (!(await playlistKeep(entry))) return;
    this.removed.delete(entry.set_video_id);
    delete this.gone[entry.set_video_id];
  }

  private heard({ entry, state, problem }: RemovalNews) {
    const id = entry.set_video_id;
    const removed = this.removed.get(id);
    if (state === "sent") {
      // Too late to undo, so the note with Undo goes.
      if (removed?.note != null) notes.drop(removed.note);
    } else if (state === "done") {
      this.removed.delete(id);
      this.changed(pages.playlists.browse_id);
    } else {
      delete this.gone[id];
      notes.show(
        `${t("Couldn't remove “{title}”.", { title: removed?.title ?? "" })} ${because(problem ?? "no_answer")}`,
        {
          error: true,
          again: () => {
            this.gone[id] = true;
            void playlistRemove(entry);
          },
        },
      );
    }
  }

  /** Changes a playlist's name, at once; the old one comes back if YouTube Music says no. */
  async rename(list: OwnPlaylist, name: string) {
    const browse = pageOf(list.id).browse_id;
    const wanted = name.trim();
    this.renaming = null;
    if (!wanted || wanted === list.title) return;
    this.names[browse] = wanted;
    try {
      await playlistRename(list.id, wanted);
    } catch (e) {
      this.names[browse] = list.title;
      notes.show(`${t("Couldn't rename {playlist}.", { playlist: list.title })} ${because(accountProblem(e))}`, {
        error: true,
        again: () => void this.rename(list, wanted),
      });
      return;
    }
    await pinStore.rename(`youtube:${browse}`, wanted);
  }

  /** Deletes a playlist. Gives why it failed, or null when it is gone. */
  async destroy(list: OwnPlaylist): Promise<string | null> {
    const browse = pageOf(list.id).browse_id;
    try {
      await playlistDelete(list.id);
    } catch (e) {
      return because(accountProblem(e));
    }
    this.deleted[browse] = true;
    youtube.pages = youtube.pages.filter((p) => p.browse_id !== browse);
    await pinStore.drop(`youtube:${browse}`);
    notes.show(t("Deleted {playlist}.", { playlist: list.title }));
    return null;
  }

  /** The account changed: all of this belonged to the old one. */
  private accountChanged() {
    this.picking = null;
    this.creating = false;
    this.renaming = null;
    this.deleting = null;
    this.gone = {};
    this.names = {};
    this.deleted = {};
    this.removed.clear();
  }

  async connect(): Promise<() => void> {
    youtube.onaccount.push(() => this.accountChanged());
    return onPlaylistRemoval((news) => this.heard(news));
  }
}

export const playlists = new PlaylistStore();
