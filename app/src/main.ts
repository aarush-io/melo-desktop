import { mount } from "svelte";
import App from "./App.svelte";
import { startSliding } from "./lib/slide";
import { startTooltips } from "./lib/tooltip";
import { applyLastLook } from "./lib/theme";
import MiniPlayer from "./screens/MiniPlayer.svelte";
import "./styles/tokens.css";
import "./styles/base.css";
import "./styles/ui.css";

const target = document.getElementById("app");
if (!target) throw new Error("missing #app element");

// The mini-player is its own window, opened with ?view=mini.
const mini = new URLSearchParams(window.location.search).get("view") === "mini";

applyLastLook(mini);
startSliding();
startTooltips();

export default mini ? mount(MiniPlayer, { target }) : mount(App, { target });
