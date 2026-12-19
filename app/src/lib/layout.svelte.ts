// The window's layout as the user left it: how wide the sidebar and side panel are, and
// whether the sidebar is folded to icons. Kept on this computer only, between runs.

const KEY = "melo.layout";

export const SIDEBAR_MIN = 200;
export const SIDEBAR_MAX = 320;
export const PANEL_MIN = 280;
export const PANEL_MAX = 480;

interface Saved {
  sidebarWidth: number;
  sidebarFolded: boolean;
  panelWidth: number;
}

const defaults: Saved = { sidebarWidth: 240, sidebarFolded: false, panelWidth: 340 };

function clamp(value: unknown, lo: number, hi: number, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value)
    ? Math.min(hi, Math.max(lo, Math.round(value)))
    : fallback;
}

function load(): Saved {
  try {
    const raw = JSON.parse(localStorage.getItem(KEY) ?? "{}") as Partial<Saved>;
    return {
      sidebarWidth: clamp(raw.sidebarWidth, SIDEBAR_MIN, SIDEBAR_MAX, defaults.sidebarWidth),
      sidebarFolded: raw.sidebarFolded === true,
      panelWidth: clamp(raw.panelWidth, PANEL_MIN, PANEL_MAX, defaults.panelWidth),
    };
  } catch {
    return { ...defaults };
  }
}

class Layout {
  sidebarWidth = $state(defaults.sidebarWidth);
  /** Folded by the user, with the button or Ctrl+B. */
  sidebarFolded = $state(defaults.sidebarFolded);
  panelWidth = $state(defaults.panelWidth);
  /** The window's width, kept up to date by the app. */
  windowWidth = $state(typeof window === "undefined" ? 1200 : window.innerWidth);

  constructor() {
    if (typeof localStorage !== "undefined") Object.assign(this, load());
  }

  /** Under 1000 px the sidebar shows icons only, whatever the user chose. */
  get rail(): boolean {
    return this.sidebarFolded || this.windowWidth < 1000;
  }

  /**
   * The side panel floats over the page instead of pushing it aside when the window is
   * under 1100 px, or when pushing would leave the page under 680 px.
   */
  get panelFloats(): boolean {
    const sidebar = this.rail ? 72 : this.sidebarWidth;
    return this.windowWidth < 1100 || this.windowWidth - sidebar - this.panelWidth < 680;
  }

  setSidebarWidth(px: number) {
    this.sidebarWidth = clamp(px, SIDEBAR_MIN, SIDEBAR_MAX, this.sidebarWidth);
    this.save();
  }

  setPanelWidth(px: number) {
    this.panelWidth = clamp(px, PANEL_MIN, PANEL_MAX, this.panelWidth);
    this.save();
  }

  toggleSidebar() {
    // In a narrow window the rail is forced, so the button unfolds nothing; it stays a
    // choice for when the window grows again.
    this.sidebarFolded = !this.sidebarFolded;
    this.save();
  }

  private save() {
    try {
      const saved: Saved = {
        sidebarWidth: this.sidebarWidth,
        sidebarFolded: this.sidebarFolded,
        panelWidth: this.panelWidth,
      };
      localStorage.setItem(KEY, JSON.stringify(saved));
    } catch {
      // Private storage can be full or off; the layout then lasts for this run only.
    }
  }
}

export const layout = new Layout();
