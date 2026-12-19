// Melo Together as the UI sees it: the room this computer is in, kept outside the screens so
// it survives switching screens, and the passing lines the room says.

import { t } from "./i18n.svelte";

import { onTogetherEnded, onTogetherNotice, onTogetherState, togetherState } from "./api";
import { emptyRoom, type RoomEndReason, type RoomNotice, type RoomState } from "./types";

/** A room notice as a line for the person using this computer. */
export function noticeText(n: RoomNotice): string {
  switch (n.kind) {
    case "joined":
      return `${n.value} joined the room.`;
    case "left":
      return `${n.value} left the room.`;
    case "new_host":
      return `${n.value} is the host now.`;
    case "you_are_host":
      return t("You're the host now.");
    case "added":
      return n.value.more > 0
        ? `${n.value.by} added ${n.value.title} and ${n.value.more} more.`
        : `${n.value.by} added ${n.value.title}.`;
    case "added_to_room":
      return t("Added to the room's queue.");
    case "queue_full":
      return t("The room's queue is full.");
    case "host_controls":
      return t("Only the host can do that in this room.");
    case "not_shareable":
      return t("That song is on this computer only, so the room can't play it.");
    case "room_back":
      return t("The room is back.");
  }
}

export function endedText(reason: RoomEndReason): string {
  switch (reason) {
    case "ended":
      return t("The host ended the room.");
    case "removed":
      return t("The host removed you from the room.");
    case "gone":
      return t("The room is gone. The server may have restarted.");
  }
}

class TogetherStore {
  room = $state<RoomState>({ ...emptyRoom });
  /** The last line the room said, for the app's message area. */
  notice = $state<string | null>(null);
  /** An invite a link opened, waiting on the Together screen. */
  invite = $state<string | null>(null);

  get inRoom() {
    return this.room.code !== null;
  }

  get isHost() {
    return this.room.you?.isHost === true;
  }

  async connect(): Promise<() => void> {
    togetherState()
      .then((s) => (this.room = s))
      .catch(() => {});
    const offs = await Promise.all([
      onTogetherState((s) => (this.room = s)),
      onTogetherNotice((n) => (this.notice = noticeText(n))),
      onTogetherEnded((r) => (this.notice = endedText(r))),
    ]);
    return () => offs.forEach((off) => off());
  }
}

export const together = new TogetherStore();
