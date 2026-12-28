// Specchio dei tipi Rust (serde). Se cambi qualcosa là, cambialo anche qui.

export type DenoiseMode = "light" | "strong";

export type FxParams =
  | { kind: "denoise"; mode: DenoiseMode }
  | { kind: "gate"; threshold_db: number; release_ms: number }
  | { kind: "eq"; low_db: number; mid_db: number; high_db: number }
  | { kind: "compressor"; amount: number }
  | { kind: "ducking"; depth_db: number }
  | { kind: "normalize"; target_lufs: number }
  | { kind: "limiter"; ceiling_db: number }
  | { kind: "voice"; tone: VoiceTone; vocoder: VoiceVocoder; color: VoiceColor; space: VoiceSpace; mix: number; pitch: number };

export type VoiceTone = "normale" | "maschile" | "demone" | "personalizzato" | "autotune";
export type VoiceVocoder =
  | "nessuno"
  | "robot"
  | "tetris"
  | "gangster"
  | "gangster_full"
  | "gangster_mono_v5_full"
  | "carol_of_the_bells"
  | "blue_da_ba_dee"
  | "lacrimosa"
  | "i_miss_the_rage"
  | "all_star"
  | "the_next_episode"
  | "macarena";
export type VoiceColor = "nessuno" | "radio" | "alieno";
export type VoiceSpace = "nessuno" | "eco" | "caverna";

export type FxKind = FxParams["kind"];
export type FxSlot = FxParams & { on: boolean };

export type InputSource =
  | { type: "device"; device: string | null }
  | { type: "app"; exe: string | null }
  | { type: "loopback"; device: string | null }
  | { type: "soundboard" };

export interface Routes {
  monitor: boolean;
  virtual_mic: boolean;
}

export interface InputStrip {
  id: string;
  name: string;
  source: InputSource;
  gain_db: number;
  mute: boolean;
  voice: boolean;
  routes: Routes;
  sends: Sends;
  chain: FxSlot[];
}

export interface Sends {
  monitor_db: number;
  virtual_mic_db: number;
}

export type BusId = "monitor" | "virtual_mic";

export interface OutputBus {
  name: string;
  device: string | null;
  gain_db: number;
  mute: boolean;
  chain: FxSlot[];
}

export interface EngineConfig {
  inputs: InputStrip[];
  monitor: OutputBus;
  virtual_mic: OutputBus;
  latency_ms: number;
  exclusive_virtual_mic: boolean;
}

export type PlayMode = "once" | "loop" | "hold";
export type TriggerMode = "chord" | "sequence";

export interface HotkeyOptions {
  enabled: boolean;
  swallow: boolean;
  mode: TriggerMode;
  sequence_timeout_ms: number;
}

export interface Profile {
  id: string;
  name: string;
  bindings: Record<string, string[]>;
}

export interface Settings {
  audio: EngineConfig;
  library: {
    root: string | null;
    sounds: Record<string, { volume_db: number; mode: PlayMode }>;
    press_again_stops: boolean;
  };
  hotkeys: { active: string; profiles: Profile[]; options: HotkeyOptions };
  app: { close_to_tray: boolean; theme: string; auto_update: boolean };
}

export interface DeviceInfo {
  id: string;
  name: string;
  is_default: boolean;
}

export interface DeviceList {
  inputs: DeviceInfo[];
  outputs: DeviceInfo[];
  vb_cable: DeviceInfo | null;
}

export interface EngineStatus {
  running: boolean;
  clock_device: string | null;
  monitor_device: string | null;
  virtual_mic_device: string | null;
  latency_ms: number;
  virtual_exclusive: boolean;
  problems: string[];
}

export interface SoundInfo {
  id: string;
  name: string;
  category: string;
  file: string;
  duration: number | null;
  error: string | null;
}

export interface LibraryPayload {
  root: string | null;
  sounds: SoundInfo[];
  loading: boolean;
}

export interface AppInfo {
  exe: string;
  pid: number;
}

export interface Snapshot {
  settings: Settings;
  devices: DeviceList;
  status: EngineStatus;
  library: LibraryPayload;
  hotkeys_global: boolean;
  hotkeys_note: string | null;
  hotkeys_can_block: boolean;
  platform: "windows" | "linux" | "macos" | string;
  updater: boolean;
  autostart: boolean;
  version: string;
}

export interface MetersPayload {
  strips: { id: string; peak_db: [number, number]; gate_open: boolean | null }[];
  monitor_db: [number, number];
  virtual_mic_db: [number, number];
  playing: [number, number][];
  load: number;
  sounds: { id: string; progress: number }[];
}

export type HotkeyEvent =
  | { type: "pressed"; action: string }
  | { type: "released"; action: string }
  | { type: "recorded"; combo: string[] }
  | { type: "record_cancelled" }
  | { type: "key"; code: string; down: boolean };
