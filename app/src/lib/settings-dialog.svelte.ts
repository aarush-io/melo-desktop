// Settings opens as a dialog over whatever screen is showing, with a list of groups on the
// left. This holds whether it is open and which group is showing.

export type SettingsGroup = "appearance" | "themes" | "playback" | "accounts" | "shortcuts" | "storage" | "about";

class SettingsDialog {
  open = $state(false);
  group = $state<SettingsGroup>("appearance");

  show(group?: SettingsGroup) {
    if (group) this.group = group;
    this.open = true;
  }

  close() {
    this.open = false;
  }
}

export const settingsDialog = new SettingsDialog();
