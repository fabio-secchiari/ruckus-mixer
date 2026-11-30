import "@fontsource-variable/archivo/standard.css";
import "@fontsource/ibm-plex-sans/400.css";
import "@fontsource/ibm-plex-sans/500.css";
import "@fontsource/ibm-plex-sans/600.css";
import "@fontsource-variable/jetbrains-mono/index.css";
import "./app.css";
import { mount } from "svelte";
import App from "./App.svelte";

// Fuori da Tauri (npm run dev nel browser) usa dati finti per vedere la grafica.
if (!("__TAURI_INTERNALS__" in window)) {
  const { install } = await import("./lib/preview");
  install();
}

mount(App, { target: document.getElementById("app")! });
