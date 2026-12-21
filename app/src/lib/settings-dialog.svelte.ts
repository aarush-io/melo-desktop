// Settings opens as a dialog over whatever screen is showing, with a list of groups on the
// left. This holds whether it is open, which group is showing, and a row to bring into view.

export type SettingsGroup = "appearance" | "themes" | "playback" | "accounts" | "shortcuts" | "storage" | "about";

class SettingsDialog {
  open = $state(false);
  group = $state<SettingsGroup>("appearance");
  /** What is typed in Settings' search box. */
  query = $state("");
  /** The English label of a row to scroll to and point out, once. */
  target = $state<string | null>(null);

  show(group?: SettingsGroup) {
    if (group) this.group = group;
    this.open = true;
  }

  /** Opens Settings at one row and points it out. */
  reveal(group: SettingsGroup, label: string) {
    this.group = group;
    this.query = "";
    this.target = label;
    this.open = true;
  }

  close() {
    this.open = false;
    this.query = "";
  }
}

export const settingsDialog = new SettingsDialog();
