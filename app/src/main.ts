import { mount } from "svelte";
import App from "./App.svelte";
import { startSliding } from "./lib/slide";
import { startTooltips } from "./lib/tooltip";
import { applyLastLook } from "./lib/theme";
import DesktopLyrics from "./screens/DesktopLyrics.svelte";
import MiniPlayer from "./screens/MiniPlayer.svelte";
import "./styles/tokens.css";
import "./styles/base.css";
import "./styles/ui.css";

const target = document.getElementById("app");
if (!target) throw new Error("missing #app element");

// The mini-player and the desktop lyrics are windows of their own, opened with ?view=.
const view = new URLSearchParams(window.location.search).get("view");
const small = view === "mini" ? MiniPlayer : view === "desktop-lyrics" ? DesktopLyrics : null;

applyLastLook(small !== null);
startSliding();
startTooltips();

export default small ? mount(small, { target }) : mount(App, { target });
