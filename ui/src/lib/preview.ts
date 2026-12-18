// Anteprima nel browser: `npm run dev` senza Tauri mostra la UI con dati finti.
// Serve a lavorare sulla grafica senza Windows e senza schede audio. Non finisce nell'app vera.
import { mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import type { FxSlot, InputStrip, MetersPayload, Settings, Snapshot, SoundInfo } from "./types";

const eqFlat: FxSlot = { on: false, kind: "eq", low_db: 0, mid_db: 0, high_db: 0 };

const settings: Settings = {
  audio: {
    inputs: [
      {
        id: "mic", name: "Microfono", source: { type: "device", device: null }, gain_db: 0, mute: false, voice: true,
        routes: { monitor: false, virtual_mic: true }, sends: { monitor_db: 0, virtual_mic_db: 0 },
        chain: [
          { on: true, kind: "denoise", mode: "light" },
          { on: true, kind: "gate", threshold_db: -42, release_ms: 120 },
          { on: true, kind: "voice", tone: "autotune", vocoder: "nessuno", color: "nessuno", space: "eco", mix: 100, pitch: 0 },
          { on: false, kind: "eq", low_db: -2, mid_db: 0, high_db: 2 },
          { on: true, kind: "compressor", amount: 35 },
        ],
      },
      {
        id: "app", name: "Brave", source: { type: "app", exe: "brave.exe" }, gain_db: -8, mute: false, voice: false,
        routes: { monitor: false, virtual_mic: true }, sends: { monitor_db: 0, virtual_mic_db: 0 },
        chain: [{ on: false, kind: "voice", tone: "normale", vocoder: "nessuno", color: "nessuno", space: "nessuno", mix: 100, pitch: 0 }, { on: true, kind: "ducking", depth_db: -12 }, { ...eqFlat }],
      },
      {
        id: "soundboard", name: "Soundboard", source: { type: "soundboard" }, gain_db: -3, mute: false, voice: false,
        routes: { monitor: true, virtual_mic: true }, sends: { monitor_db: -6, virtual_mic_db: 0 },
        chain: [{ on: true, kind: "normalize", target_lufs: -16 }, { ...eqFlat }],
      },
    ],
    monitor: { name: "Cuffie", device: null, gain_db: 0, mute: false, chain: [{ ...eqFlat }, { on: false, kind: "limiter", ceiling_db: -1 }] },
    virtual_mic: { name: "Mic virtuale", device: null, gain_db: 0, mute: false, chain: [{ on: true, kind: "limiter", ceiling_db: -1 }, { ...eqFlat }] },
    latency_ms: 15,
    exclusive_virtual_mic: true,
  },
  library: { root: "C:\\Users\\tu\\Music\\Ruckus Soundboard", sounds: { "Musica/ascensore.ogg": { volume_db: -6, mode: "loop" }, "Meme/sirena.mp3": { volume_db: 0, mode: "hold" } }, press_again_stops: false },
  hotkeys: {
    active: "tastierino",
    profiles: [
      {
        id: "tastierino",
        name: "Tastierino",
        bindings: {
          stop_all: ["ControlRight", "Numpad0"],
          mute_mic: ["ControlRight", "NumpadDecimal"],
          toggle_compact: ["ControlRight", "NumpadEnter"],
          next_profile: ["ControlRight", "NumpadAdd"],
        },
      },
      { id: "profilo1", name: "Tasti macro", bindings: { stop_all: ["Pause"] } },
    ],
    options: { enabled: true, swallow: true, mode: "chord", sequence_timeout_ms: 1500 },
  },
  app: { close_to_tray: true, theme: "builtin:ruckus", auto_update: true },
};

const files: [string, string, number][] = [
  ["Meme", "vine-boom.mp3", 1.2], ["Meme", "bruh.ogg", 0.8], ["Meme", "trombone-triste.wav", 3.6], ["Meme", "airhorn.mp3", 2.1],
  ["Meme", "errore-windows.wav", 0.9], ["Meme", "risate-registrate.mp3", 4.5], ["Meme", "dun-dun-duuun.mp3", 2.8], ["Meme", "bonk.wav", 0.5],
  ["Meme", "sirena.mp3", 3], ["Musica", "ascensore.ogg", 14], ["Musica", "applausi.flac", 5], ["Generale", "fischio-arbitro.mp3", 1.6],
];
const sounds: SoundInfo[] = files.map(([cat, file, duration]) => {
  const id = cat === "Generale" ? file : `${cat}/${file}`;
  const stem = file.replace(/\.[^.]+$/, "").replace(/[-_]/g, " ");
  return { id, name: stem[0].toUpperCase() + stem.slice(1), category: cat, file, duration, error: null };
});
const PAD = ["Numpad1", "Numpad2", "Numpad3", "Numpad4", "Numpad5", "Numpad6", "Numpad7", "Numpad8", "Numpad9"];
sounds.slice(0, 9).forEach((s, i) => (settings.hotkeys.profiles[0].bindings["sound:" + s.id] = ["ControlRight", PAD[i]]));

const snapshot = (): Snapshot => ({
  settings: structuredClone(settings),
  devices: {
    inputs: [
      { id: "in-g432", name: "Microfono (Logitech G432 Gaming Headset)", is_default: true },
      { id: "in-c920", name: "Microfono (HD Webcam C920)", is_default: false },
    ],
    outputs: [
      { id: "out-g432", name: "Altoparlanti (Logitech G432 Gaming Headset)", is_default: true },
      { id: "out-dell", name: "Altoparlanti (Dell AC511 USB SoundBar)", is_default: false },
      { id: "out-cable", name: "CABLE Input (VB-Audio Virtual Cable)", is_default: false },
    ],
    vb_cable: { id: "out-cable", name: "CABLE Input (VB-Audio Virtual Cable)", is_default: false },
  },
  status: {
    running: true, clock_device: "CABLE Input (VB-Audio Virtual Cable)", monitor_device: "Altoparlanti (Logitech G432 Gaming Headset)",
    virtual_mic_device: "CABLE Input (VB-Audio Virtual Cable)", latency_ms: 35, virtual_exclusive: true, problems: [],
  },
  library: { root: settings.library.root, sounds, loading: false },
  hotkeys_global: false,
  hotkeys_note: null,
  hotkeys_can_block: true,
  platform: "windows",
  updater: true,
  autostart: true,
  version: "0.1.0 (anteprima)",
});

const strip = (id: string) => settings.audio.inputs.find((s) => s.id === id) as InputStrip;
// Per i meter finti: un canale tolto conta come muto.
const live = (id: string) => settings.audio.inputs.find((s) => s.id === id) ?? { mute: true, gain_db: 0 };
const playing = new Map<string, number>();

export function install() {
  mockIPC(
    (cmd, a) => {
      const p = (a ?? {}) as Record<string, any>;
      switch (cmd) {
        case "get_snapshot": return snapshot();
        case "get_apps": return [{ exe: "brave.exe", pid: 1 }, { exe: "Spotify.exe", pid: 2 }, { exe: "RainbowSix.exe", pid: 3 }];
        case "get_devices": return snapshot().devices;
        case "get_library": return snapshot().library;
        case "set_strip_gain": strip(p.id).gain_db = p.gainDb; return;
        case "set_strip_mute": strip(p.id).mute = p.mute; return;
        case "set_strip_routes": strip(p.id).routes = p.routes; return;
        case "set_strip_fx": strip(p.id).chain[p.slot] = p.fx; return;
        case "remove_input": settings.audio.inputs = settings.audio.inputs.filter((x) => x.id !== p.id); return;
        case "set_strip_send": strip(p.id).sends[p.bus === "monitor" ? "monitor_db" : "virtual_mic_db"] = p.db; return;
        case "play_sound": playing.set(p.id, performance.now()); return;
        case "stop_all": playing.clear(); return;
        case "set_binding": {
          const prof = settings.hotkeys.profiles.find((x) => x.id === settings.hotkeys.active)!;
          if (p.keys) prof.bindings[p.action] = p.keys;
          else delete prof.bindings[p.action];
          emit("settings", structuredClone(settings));
          return null;
        }
        case "set_active_profile": settings.hotkeys.active = p.id; emit("settings", structuredClone(settings)); return;
        case "start_recording": return false;
        case "list_themes": return [{ file: "tramonto.json", content: JSON.stringify({ name: "Tramonto", author: "esempio", description: "Tema d'esempio caricato da file.", scheme: "dark", colors: { bg: "#1a1220", panel: "#231829", panel2: "#2c1f33", well: "#120c16", line: "#3b2b44", line2: "#523d5e", fg: "#f3e9f5", muted: "#b59cbd", dim: "#7d6585", accent: "#ff8a5c", accentInk: "#200a02", ok: "#7ee0a1", warn: "#ffd166", hot: "#ff5d8f" } }) }];
        case "set_theme": settings.app.theme = p.id; emit("settings", structuredClone(settings)); return;
        case "set_autostart": return p.enabled;
        default: return null;
      }
    },
    { shouldMockEvents: true },
  );

  // Segnali finti: voce a raffiche, musica continua, suoni quando premi un pad.
  let talk = false, until = 0;
  setInterval(() => {
    const now = performance.now();
    if (now > until) { talk = !talk; until = now + (talk ? 900 + Math.random() * 2000 : 700 + Math.random() * 1500); }
    const r = Math.random;
    const mic = live("mic").mute ? -100 : talk ? -22 + r() * 8 + live("mic").gain_db : -100;
    const music = live("app").mute ? -100 : -14 + Math.sin(now / 400) * 3 + r() * 4 + live("app").gain_db + (talk ? -12 : 0);
    for (const [id, t0] of playing) if (now - t0 > (sounds.find((s) => s.id === id)?.duration ?? 1) * 1000) playing.delete(id);
    const sb = playing.size && !live("soundboard").mute ? -10 + r() * 5 + live("soundboard").gain_db : -100;
    const st = (v: number): [number, number] => [v, v - r() * 1.5];
    const payload: MetersPayload = {
      strips: [
        { id: "mic", peak_db: st(mic), gate_open: talk },
        { id: "app", peak_db: st(music), gate_open: null },
        { id: "soundboard", peak_db: st(sb), gate_open: null },
      ],
      monitor_db: st(Math.max(sb, -100)),
      virtual_mic_db: st(Math.min(-1, Math.max(mic, music, sb))),
      playing: [],
      load: 0.021 + r() * 0.004,
      sounds: [...playing].map(([id, t0]) => ({ id, progress: (now - t0) / 1000 / (sounds.find((s) => s.id === id)?.duration ?? 1) })),
    };
    emit("meters", payload);
  }, 33);
}
