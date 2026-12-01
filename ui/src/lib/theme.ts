// Temi: un file JSON con i colori (e facoltativamente font, arrotondamento e CSS extra).
// Formato completo in docs/TEMI.md. I colori mancanti prendono quelli del tema Ruckus.

export const TOKENS = [
  "bg", "panel", "panel2", "well", "line", "line2", "fg", "muted", "dim",
  "accent", "accentInk", "ok", "warn", "hot",
  "ledOff", "capTop", "capBottom", "capBorder", "knob", "knobBorder",
] as const;
export type Token = (typeof TOKENS)[number];

const CSS_VAR: Record<Token, string> = {
  bg: "--bg", panel: "--panel", panel2: "--panel-2", well: "--well", line: "--line", line2: "--line-2",
  fg: "--fg", muted: "--muted", dim: "--dim", accent: "--accent", accentInk: "--accent-ink",
  ok: "--ok", warn: "--warn", hot: "--hot", ledOff: "--led-off",
  capTop: "--cap-top", capBottom: "--cap-bottom", capBorder: "--cap-border", knob: "--knob", knobBorder: "--knob-border",
};

export interface Theme {
  /** `builtin:<id>` o `file:<nome>.json` */
  id: string;
  name: string;
  author?: string;
  description?: string;
  scheme: "dark" | "light";
  colors: Partial<Record<Token, string>>;
  fonts?: { display?: string; body?: string; mono?: string };
  /** Arrotondamento base in pixel (default 8). */
  radius?: number;
  /** CSS aggiuntivo, come i temi di Discord. */
  css?: string;
  file?: string;
}

export const BUILTIN: Theme[] = [
  {
    id: "builtin:ruckus", name: "Ruckus", author: "Ruckus", scheme: "dark", description: "Grafite e ambra, come la retroilluminazione di un mixer.",
    colors: {
      bg: "#111318", panel: "#191c23", panel2: "#20242d", well: "#0b0d11", line: "#2b303b", line2: "#3a4150",
      fg: "#e5e7eb", muted: "#8d94a2", dim: "#5a6170", accent: "#f1a544", accentInk: "#1b1306", ok: "#58cf86", warn: "#efc243", hot: "#ff5a4c",
    },
  },
  {
    id: "builtin:ghiaccio", name: "Ghiaccio", author: "Ruckus", scheme: "dark", description: "Blu notte e ciano, freddo e pulito.",
    colors: {
      bg: "#0d131e", panel: "#141c29", panel2: "#1a2434", well: "#080c14", line: "#243145", line2: "#33445d",
      fg: "#e4ecf6", muted: "#8c9ab0", dim: "#58667d", accent: "#5cc8ff", accentInk: "#03121c", ok: "#4fd6a0", warn: "#f2c94c", hot: "#ff6b6b",
    },
  },
  {
    id: "builtin:console-rossa", name: "Console rossa", author: "Ruckus", scheme: "dark", description: "Nero caldo e rosso da studio di registrazione.",
    colors: {
      bg: "#121010", panel: "#1b1717", panel2: "#241e1e", well: "#0b0909", line: "#342b2b", line2: "#4a3d3d",
      fg: "#efe6e4", muted: "#a39592", dim: "#6e605d", accent: "#ff4d3d", accentInk: "#1a0503", ok: "#7bd389", warn: "#ffc857", hot: "#ff2d55",
    },
  },
  {
    id: "builtin:carta", name: "Carta", author: "Ruckus", scheme: "light", description: "Tema chiaro per stanze luminose.",
    colors: {
      bg: "#e7e9ec", panel: "#f5f6f7", panel2: "#ffffff", well: "#dde0e5", line: "#cdd1d8", line2: "#b5bac4",
      fg: "#1b1e23", muted: "#555c68", dim: "#868d99", accent: "#d9480f", accentInk: "#ffffff", ok: "#2f9e44", warn: "#e09f00", hot: "#e03131",
      ledOff: "#cfd3da", capTop: "#ffffff", capBottom: "#e3e6ea", capBorder: "#aeb4be", knob: "#ffffff", knobBorder: "#aeb4be",
    },
  },
  {
    id: "builtin:glitch", name: "Glitch", author: "Ruckus", scheme: "dark",
    description: "Nero, magenta e ciano con righe di scansione e glitch, ispirato a DedSec di Watch Dogs.",
    colors: {
      bg: "#050507", panel: "#0b0b10", panel2: "#121219", well: "#000000", line: "#24242f", line2: "#3a3a4a",
      fg: "#f0f0f5", muted: "#a3a3b8", dim: "#66667a", accent: "#ff1f8f", accentInk: "#000000", ok: "#19f0ff", warn: "#ffe600", hot: "#ff2d4b",
      ledOff: "#15151d", capTop: "#1d1d27", capBottom: "#0b0b10", capBorder: "#ff1f8f", knob: "#0b0b10", knobBorder: "#19f0ff",
    },
    fonts: { display: '"JetBrains Mono Variable", ui-monospace, Consolas, monospace' },
    radius: 0,
    css: `
/* Righe di scansione e un velo di griglia, come un terminale. */
body {
  background-image:
    repeating-linear-gradient(0deg, rgba(255,255,255,0.028) 0 1px, transparent 1px 3px),
    radial-gradient(ellipse at 20% 0%, rgba(255,31,143,0.10), transparent 55%),
    radial-gradient(ellipse at 100% 100%, rgba(25,240,255,0.08), transparent 50%) !important;
  background-attachment: fixed !important;
}
::selection { background: #ff1f8f; color: #000; }
/* Angoli tagliati. */
.panel, .top, .strip, .pedal, .pad, .tile, .theme {
  clip-path: polygon(0 0, calc(100% - 12px) 0, 100% 12px, 100% 100%, 12px 100%, 0 calc(100% - 12px));
}
/* Titoli con lo sdoppiamento magenta/ciano. */
.name, h2, h3, .summary, .selname {
  text-transform: uppercase;
  letter-spacing: 0.06em;
  text-shadow: 2px 0 rgba(255,31,143,0.85), -2px 0 rgba(25,240,255,0.85);
}
.name { animation: ruckus-glitch 5s steps(1) infinite; }
@keyframes ruckus-glitch {
  0%, 92%, 100% { transform: none; text-shadow: 2px 0 rgba(255,31,143,0.85), -2px 0 rgba(25,240,255,0.85); }
  93% { transform: translateX(2px) skewX(-8deg); text-shadow: -3px 0 #ff1f8f, 3px 0 #19f0ff; }
  95% { transform: translateX(-2px); clip-path: inset(30% 0 40% 0); }
  97% { transform: none; text-shadow: 4px 0 #19f0ff, -4px 0 #ff1f8f; }
}
/* Schede e pulsanti attivi pieni, come un'interfaccia da hacker. */
.tab[aria-selected="true"], .channels button[aria-pressed="true"], .tabs button[aria-selected="true"] {
  background: #ff1f8f !important; color: #000 !important; box-shadow: none !important;
}
.btn { letter-spacing: 0.14em; }
.btn:hover:not(:disabled) { border-color: #19f0ff !important; color: #19f0ff !important; }
kbd { border-color: #19f0ff !important; color: #19f0ff !important; }
.label { color: #19f0ff !important; }
.status { color: #ff1f8f !important; }
`,
  },
  {
    id: "builtin:alto-contrasto", name: "Alto contrasto", author: "Ruckus", scheme: "dark", description: "Massima leggibilità.",
    colors: {
      bg: "#000000", panel: "#0b0b0b", panel2: "#161616", well: "#000000", line: "#5c5c5c", line2: "#8c8c8c",
      fg: "#ffffff", muted: "#d6d6d6", dim: "#a8a8a8", accent: "#ffd400", accentInk: "#000000", ok: "#00e676", warn: "#ffd400", hot: "#ff1744",
    },
  },
];

const isColor = (v: unknown): v is string => typeof v === "string" && v.length < 64 && CSS.supports("color", v);
const isFont = (v: unknown): v is string => typeof v === "string" && v.length < 200 && !/[;{}<>]/.test(v);

/** Legge un file tema. Ritorna il tema o un messaggio d'errore comprensibile. */
export function parseTheme(content: string, file: string): Theme | string {
  let raw: any;
  try {
    raw = JSON.parse(content);
  } catch (e) {
    return `${file}: non è un JSON valido (${(e as Error).message})`;
  }
  if (typeof raw?.name !== "string" || !raw.name.trim()) return `${file}: manca "name"`;
  if (typeof raw.colors !== "object" || raw.colors === null) return `${file}: manca "colors"`;
  const colors: Theme["colors"] = {};
  const bad: string[] = [];
  for (const t of TOKENS) {
    if (raw.colors[t] === undefined) continue;
    if (isColor(raw.colors[t])) colors[t] = raw.colors[t];
    else bad.push(t);
  }
  if (bad.length) return `${file}: colori non validi: ${bad.join(", ")}`;
  const fonts: Theme["fonts"] = {};
  for (const k of ["display", "body", "mono"] as const) if (isFont(raw.fonts?.[k])) fonts[k] = raw.fonts[k];
  return {
    id: "file:" + file,
    file,
    name: raw.name.trim().slice(0, 40),
    author: typeof raw.author === "string" ? raw.author.slice(0, 40) : undefined,
    description: typeof raw.description === "string" ? raw.description.slice(0, 120) : undefined,
    scheme: raw.scheme === "light" ? "light" : "dark",
    colors,
    fonts,
    radius: typeof raw.radius === "number" && raw.radius >= 0 && raw.radius <= 20 ? raw.radius : undefined,
    css: typeof raw.css === "string" ? raw.css.slice(0, 50_000) : undefined,
  };
}

/** Il tema in formato file, pronto da salvare e modificare. */
export function themeToJson(t: Theme): string {
  const { name, author, description, scheme, colors, fonts, radius, css } = t;
  const full: Record<string, string> = {};
  const base = BUILTIN[0].colors;
  for (const k of TOKENS) {
    const v = colors[k] ?? base[k];
    if (v) full[k] = v;
  }
  return JSON.stringify({ name, author, description, scheme, colors: full, fonts, radius, css }, null, 2);
}

let version = 0;
/** Cambia ogni volta che si applica un tema (il meter su canvas rilegge i colori). */
export const themeVersion = () => version;

export function applyTheme(t: Theme) {
  const root = document.documentElement;
  for (const k of TOKENS) root.style.removeProperty(CSS_VAR[k]);
  for (const [k, v] of Object.entries(t.colors)) if (v) root.style.setProperty(CSS_VAR[k as Token], v);
  root.style.colorScheme = t.scheme;
  root.dataset.scheme = t.scheme;
  for (const k of ["display", "body", "mono"] as const) {
    const v = t.fonts?.[k];
    if (v) root.style.setProperty(`--f-${k}`, v);
    else root.style.removeProperty(`--f-${k}`);
  }
  if (t.radius !== undefined) root.style.setProperty("--radius", t.radius + "px");
  else root.style.removeProperty("--radius");
  let style = document.getElementById("ruckus-theme-css") as HTMLStyleElement | null;
  if (!style) {
    style = document.createElement("style");
    style.id = "ruckus-theme-css";
    document.head.appendChild(style);
  }
  style.textContent = t.css ?? "";
  version++;
}

/** Colore risolto di una variabile CSS (per il canvas). */
export function cssColor(name: string): string {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim() || "#888";
}
