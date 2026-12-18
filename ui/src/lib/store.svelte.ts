import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import { BUILTIN, applyTheme, parseTheme, type Theme } from "./theme";
import type { AppInfo, BusId, DeviceList, EngineStatus, HotkeyEvent, LibraryPayload, MetersPayload, Settings } from "./types";

export type View = "mixer" | "voice" | "board" | "keys" | "settings";
/** Canale selezionato nel rack effetti: id di un ingresso oppure `bus:monitor` / `bus:virtual_mic`. */
export type Selection = string;

export const app = $state({
  ready: false,
  error: "",
  settings: null as Settings | null,
  devices: { inputs: [], outputs: [], vb_cable: null } as DeviceList,
  status: { running: false, clock_device: null, monitor_device: null, virtual_mic_device: null, latency_ms: 0, virtual_exclusive: false, problems: [] } as EngineStatus,
  library: { root: null, sounds: [], loading: false } as LibraryPayload,
  apps: [] as AppInfo[],
  hotkeysGlobal: false,
  hotkeysNote: null as string | null,
  hotkeysCanBlock: false,
  platform: "windows" as string,
  updater: false,
  autostart: false,
  version: "",
  userThemes: [] as Theme[],
  themeErrors: [] as string[],
});

export async function loadThemes() {
  try {
    const files = await api.listThemes();
    const themes: Theme[] = [];
    const errors: string[] = [];
    for (const f of files) {
      const t = parseTheme(f.content, f.file);
      if (typeof t === "string") errors.push(t);
      else themes.push(t);
    }
    app.userThemes = themes;
    app.themeErrors = errors;
  } catch {
    app.userThemes = [];
  }
  applyCurrentTheme();
}

export function allThemes(): Theme[] {
  return [...BUILTIN, ...app.userThemes];
}

export function applyCurrentTheme() {
  const id = app.settings?.app.theme ?? BUILTIN[0].id;
  applyTheme(allThemes().find((t) => t.id === id) ?? BUILTIN[0]);
}

export const meters = $state({
  strips: {} as Record<string, { db: [number, number]; gate: boolean | null }>,
  monitor: [-100, -100] as [number, number],
  virtual: [-100, -100] as [number, number],
  playing: {} as Record<string, number>,
  load: 0,
});

export const ui = $state({
  view: "mixer" as View,
  selected: "mic" as Selection,
  selectedSound: null as string | null,
  /** Azione di cui stiamo registrando la scorciatoia. */
  recording: null as string | null,
  /** Azione appena attivata da tastiera (per far lampeggiare la riga). */
  lastHit: { action: "", t: 0 },
  /** Tasti premuti visti dall'hook globale (pannello «Tasti premuti ora»). */
  keysDown: [] as string[],
  toast: "",
});

let toastTimer: ReturnType<typeof setTimeout> | undefined;
export function toast(msg: string) {
  ui.toast = msg;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (ui.toast = ""), 2600);
}

export function busKey(bus: BusId): Selection {
  return "bus:" + bus;
}

/** Toglie un ingresso dal mixer e seleziona il primo rimasto. */
export async function removeInput(id: string) {
  try {
    await api.removeInput(id);
    app.settings!.audio.inputs = app.settings!.audio.inputs.filter((s) => s.id !== id);
    if (ui.selected === id) ui.selected = app.settings!.audio.inputs[0]?.id ?? "bus:virtual_mic";
  } catch (e) {
    toast(String(e));
  }
}

export async function refreshApps() {
  try {
    app.apps = await api.apps();
  } catch {
    app.apps = [];
  }
}

export async function refreshDevices() {
  app.devices = await api.devices();
}

type RecordedHandler = (combo: string[] | null) => void;
let onRecorded: RecordedHandler | null = null;
export function setRecordedHandler(h: RecordedHandler | null) {
  onRecorded = h;
}

export async function init() {
  try {
    // All'avvio il motore può non essere ancora pronto: riprova per qualche secondo prima di arrendersi.
    let s: Awaited<ReturnType<typeof api.snapshot>> | null = null;
    for (let i = 0; ; i++) {
      try {
        s = await api.snapshot();
        break;
      } catch (e) {
        if (i >= 20) throw e;
        await new Promise((r) => setTimeout(r, 250));
      }
    }
    app.settings = s.settings;
    app.devices = s.devices;
    app.status = s.status;
    app.library = s.library;
    app.hotkeysGlobal = s.hotkeys_global;
    app.hotkeysNote = s.hotkeys_note;
    app.hotkeysCanBlock = s.hotkeys_can_block;
    app.platform = s.platform;
    app.updater = s.updater;
    app.autostart = s.autostart;
    app.version = s.version;
    app.ready = true;
    applyCurrentTheme();
    loadThemes();
  } catch (e) {
    app.error = String(e);
    return;
  }
  refreshApps();

  await listen<MetersPayload>("meters", ({ payload }) => {
    const strips: typeof meters.strips = {};
    for (const s of payload.strips) strips[s.id] = { db: s.peak_db, gate: s.gate_open };
    meters.strips = strips;
    meters.monitor = payload.monitor_db;
    meters.virtual = payload.virtual_mic_db;
    const playing: Record<string, number> = {};
    for (const p of payload.sounds) playing[p.id] = p.progress;
    meters.playing = playing;
    meters.load = payload.load;
  });
  await listen<EngineStatus>("status", ({ payload }) => {
    app.status = payload;
    refreshDevices();
  });
  await listen<LibraryPayload>("library", ({ payload }) => (app.library = payload));
  await listen<Settings>("settings", ({ payload }) => {
    const themeChanged = payload.app.theme !== app.settings?.app.theme;
    app.settings = payload;
    if (themeChanged) loadThemes();
  });
  await listen<HotkeyEvent>("hotkey", ({ payload }) => {
    if (payload.type === "pressed") ui.lastHit = { action: payload.action, t: performance.now() };
    if (payload.type === "recorded") onRecorded?.(payload.combo);
    if (payload.type === "record_cancelled") onRecorded?.(null);
    if (payload.type === "key") {
      const k = payload.code;
      if (payload.down) {
        if (!ui.keysDown.includes(k)) ui.keysDown = [...ui.keysDown, k];
      } else ui.keysDown = ui.keysDown.filter((c) => c !== k);
    }
  });
}
