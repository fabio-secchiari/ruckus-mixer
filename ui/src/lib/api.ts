import { invoke } from "@tauri-apps/api/core";
import type { AppInfo, BusId, DeviceList, EngineStatus, FxSlot, HotkeyOptions, InputSource, LibraryPayload, PlayMode, Routes, Snapshot } from "./types";

// Un wrapper per comando: così TypeScript controlla nomi e argomenti.
export const api = {
  snapshot: () => invoke<Snapshot>("get_snapshot"),
  devices: () => invoke<DeviceList>("get_devices"),
  status: () => invoke<EngineStatus>("get_status"),
  apps: () => invoke<AppInfo[]>("get_apps"),

  setStripGain: (id: string, gainDb: number) => invoke<void>("set_strip_gain", { id, gainDb }),
  setStripMute: (id: string, mute: boolean) => invoke<void>("set_strip_mute", { id, mute }),
  setStripRoutes: (id: string, routes: Routes) => invoke<void>("set_strip_routes", { id, routes }),
  setStripFx: (id: string, slot: number, fx: FxSlot) => invoke<void>("set_strip_fx", { id, slot, fx }),
  setStripSend: (id: string, bus: BusId, db: number) => invoke<void>("set_strip_send", { id, bus, db }),
  setStripSource: (id: string, source: InputSource) => invoke<void>("set_strip_source", { id, source }),
  renameStrip: (id: string, name: string) => invoke<void>("rename_strip", { id, name }),
  addInput: (kind: "device" | "app" | "loopback") => invoke<string>("add_input", { kind }),
  removeInput: (id: string) => invoke<void>("remove_input", { id }),

  setBusGain: (bus: BusId, gainDb: number) => invoke<void>("set_bus_gain", { bus, gainDb }),
  setBusMute: (bus: BusId, mute: boolean) => invoke<void>("set_bus_mute", { bus, mute }),
  setBusFx: (bus: BusId, slot: number, fx: FxSlot) => invoke<void>("set_bus_fx", { bus, slot, fx }),
  setBusDevice: (bus: BusId, device: string | null) => invoke<void>("set_bus_device", { bus, device }),
  setLatency: (ms: number) => invoke<void>("set_latency", { ms }),
  setExclusiveVirtualMic: (on: boolean) => invoke<void>("set_exclusive_virtual_mic", { on }),
  restartAudio: () => invoke<void>("restart_audio"),

  library: () => invoke<LibraryPayload>("get_library"),
  setLibraryRoot: (root: string) => invoke<void>("set_library_root", { root }),
  rescanLibrary: () => invoke<void>("rescan_library"),
  openLibraryFolder: () => invoke<void>("open_library_folder"),
  play: (id: string) => invoke<void>("play_sound", { id }),
  release: (id: string) => invoke<void>("release_sound", { id }),
  stopAll: () => invoke<void>("stop_all"),
  setSoundSettings: (id: string, volumeDb: number, mode: PlayMode) => invoke<void>("set_sound_settings", { id, volumeDb, mode }),
  setPressAgainStops: (value: boolean) => invoke<void>("set_press_again_stops", { value }),

  setBinding: (action: string, keys: string[] | null) => invoke<string | null>("set_binding", { action, keys }),
  setActiveProfile: (id: string) => invoke<void>("set_active_profile", { id }),
  addProfile: (name: string, copyActive: boolean) => invoke<string>("add_profile", { name, copyActive }),
  renameProfile: (id: string, name: string) => invoke<void>("rename_profile", { id, name }),
  deleteProfile: (id: string) => invoke<void>("delete_profile", { id }),
  setHotkeyOptions: (options: HotkeyOptions) => invoke<void>("set_hotkey_options", { options }),
  startRecording: () => invoke<boolean>("start_recording"),
  cancelRecording: () => invoke<void>("cancel_recording"),
  setKeyMonitor: (on: boolean) => invoke<void>("set_key_monitor", { on }),
  autoAssign: (category: string) => invoke<number>("auto_assign", { category }),

  listThemes: () => invoke<{ file: string; content: string }[]>("list_themes"),
  importTheme: (path: string) => invoke<string>("import_theme", { path }),
  saveTheme: (name: string, content: string) => invoke<string>("save_theme", { name, content }),
  deleteTheme: (file: string) => invoke<void>("delete_theme", { file }),
  openThemesFolder: () => invoke<void>("open_themes_folder"),
  setTheme: (id: string) => invoke<void>("set_theme", { id }),

  setAutostart: (enabled: boolean) => invoke<boolean>("set_autostart", { enabled }),
  setAutoUpdate: (value: boolean) => invoke<void>("set_auto_update", { value }),
  setCloseToTray: (value: boolean) => invoke<void>("set_close_to_tray", { value }),
  toggleCompact: () => invoke<void>("toggle_compact"),
  showMain: () => invoke<void>("show_main"),
  toggleMicMute: () => invoke<void>("toggle_mic_mute"),
  toggleMicMonitor: () => invoke<void>("toggle_mic_monitor"),
};

/** Chiama `fn` al massimo ogni `ms` millisecondi, sempre con l'ultimo valore (per fader e manopole). */
export function throttle<A extends unknown[]>(fn: (...a: A) => unknown, ms = 30) {
  let last = 0;
  let timer: ReturnType<typeof setTimeout> | null = null;
  let pending: A | null = null;
  return (...a: A) => {
    pending = a;
    const now = performance.now();
    const run = () => {
      last = performance.now();
      timer = null;
      if (pending) fn(...pending);
      pending = null;
    };
    if (now - last >= ms) run();
    else if (!timer) timer = setTimeout(run, ms - (now - last));
  };
}

export const errText = (e: unknown) => (typeof e === "string" ? e : e instanceof Error ? e.message : String(e));
