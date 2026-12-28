import type { FxKind, FxSlot } from "./types";

export interface KnobDef {
  type: "knob";
  key: string;
  label: string;
  min: number;
  max: number;
  step: number;
  unit: string;
  def: number;
}
export interface SegDef {
  type: "seg";
  key: string;
  options: [string, string][];
}
export type ControlDef = KnobDef | SegDef;

export interface FxDef {
  name: string;
  short: string;
  controls: ControlDef[];
  foot: (s: FxSlot) => string;
}

/** I quattro gruppi della voce: in ogni gruppo un effetto alla volta, i gruppi si combinano. */
export type VoiceGroup = "tone" | "vocoder" | "color" | "space";
export interface VoiceOption {
  id: string;
  label: string;
  note: string;
}
export const VOICE_GROUPS: { key: VoiceGroup; label: string; none: string; options: VoiceOption[] }[] = [
  {
    key: "tone",
    label: "Tono",
    none: "normale",
    options: [
      { id: "normale", label: "Normale", note: "La tua voce" },
      { id: "autotune", label: "Autotune", note: "Parli e sembra che canti" },
      { id: "maschile", label: "Grave", note: "Più profonda e piena" },
      { id: "demone", label: "Demone", note: "Molto grave" },
      { id: "personalizzato", label: "Solo tono", note: "Usa la manopola Tono" },
    ],
  },
  {
    key: "vocoder",
    label: "Vocoder",
    none: "nessuno",
    options: [
      { id: "nessuno", label: "Nessuno", note: "" },
      { id: "robot", label: "Robot", note: "Una nota fissa" },
      { id: "tetris", label: "Tetris", note: "Canti Korobeiniki parlando" },
      { id: "gangster", label: "Coro gangster", note: "Gangsta's Paradise, accordi" },
      { id: "gangster_full", label: "Gangster pieno", note: "Accordi + melodia" },
      { id: "gangster_mono_v5_full", label: "Gangster melodia", note: "Solo la linea, più talkbox" },
      { id: "carol_of_the_bells", label: "Carol of the Bells", note: "Hark! how the bells" },
      { id: "blue_da_ba_dee", label: "Blue (Da Ba Dee)", note: "I'm blue da ba dee" },
      { id: "lacrimosa", label: "Lacrimosa", note: "Mozart, Requiem" },
      { id: "i_miss_the_rage", label: "I Miss the Rage", note: "Hook di Mario Judah" },
      { id: "all_star", label: "All Star", note: "Somebody once told me" },
      { id: "the_next_episode", label: "The Next Episode", note: "Riff synth" },
      { id: "macarena", label: "Macarena", note: "Dale a tu cuerpo" },
    ],
  },
  {
    key: "color",
    label: "Colore",
    none: "nessuno",
    options: [
      { id: "nessuno", label: "Nessuno", note: "" },
      { id: "radio", label: "Radio", note: "Ricetrasmittente" },
      { id: "alieno", label: "Alieno", note: "Metallica" },
    ],
  },
  {
    key: "space",
    label: "Spazio",
    none: "nessuno",
    options: [
      { id: "nessuno", label: "Nessuno", note: "" },
      { id: "eco", label: "Eco", note: "Ripetizioni a 380 ms" },
      { id: "caverna", label: "Caverna", note: "Eco lunga e riverbero" },
    ],
  },
];

/** Descrizione breve degli effetti voce accesi, es. «Autotune + Eco». */
export function voiceSummary(s: FxSlot): string {
  if (s.kind !== "voice") return "";
  const parts: string[] = [];
  for (const g of VOICE_GROUPS) {
    const v = (s as unknown as Record<string, string>)[g.key];
    if (v && v !== g.none) parts.push(g.options.find((o) => o.id === v)?.label ?? v);
  }
  return parts.length ? parts.join(" + ") : "Nessun effetto";
}

export const FX: Record<FxKind, FxDef> = {
  denoise: {
    name: "Riduzione rumore",
    short: "NS",
    controls: [{ type: "seg", key: "mode", options: [["light", "Leggera · RNNoise"], ["strong", "Forte · RNNoise + silenziatore"]] }],
    foot: (s) =>
      s.kind === "denoise" && s.mode === "strong"
        ? "Abbassa anche quello che resta quando non parli. Aggiunge 10 ms di ritardo come la leggera."
        : "Circa 1% di CPU. Toglie ventole, tastiera e ronzii. Aggiunge 10 ms di ritardo.",
  },
  gate: {
    name: "Noise gate",
    short: "GATE",
    controls: [
      { type: "knob", key: "threshold_db", label: "Soglia", min: -80, max: 0, step: 1, unit: "dB", def: -42 },
      { type: "knob", key: "release_ms", label: "Rilascio", min: 20, max: 500, step: 10, unit: "ms", def: 120 },
    ],
    foot: () => "La soglia è la linea arancione sul meter del canale.",
  },
  eq: {
    name: "EQ 3 bande",
    short: "EQ",
    controls: [
      { type: "knob", key: "low_db", label: "Bassi", min: -12, max: 12, step: 0.5, unit: "dB", def: 0 },
      { type: "knob", key: "mid_db", label: "Medi", min: -12, max: 12, step: 0.5, unit: "dB", def: 0 },
      { type: "knob", key: "high_db", label: "Alti", min: -12, max: 12, step: 0.5, unit: "dB", def: 0 },
    ],
    foot: () => "Bassi 120 Hz · Medi 1,2 kHz · Alti 6 kHz. Doppio clic su una manopola per azzerarla.",
  },
  compressor: {
    name: "Compressore",
    short: "COMP",
    controls: [{ type: "knob", key: "amount", label: "Presenza", min: 0, max: 100, step: 1, unit: "%", def: 35 }],
    foot: () => "Una manopola sola: alza i sussurri, abbassa le urla.",
  },
  ducking: {
    name: "Ducking",
    short: "DUCK",
    controls: [{ type: "knob", key: "depth_db", label: "Abbassa di", min: -40, max: 0, step: 1, unit: "dB", def: -12 }],
    foot: () => "Abbassa questo canale mentre parli al microfono, poi lo riporta su.",
  },
  normalize: {
    name: "Normalizza",
    short: "NORM",
    controls: [{ type: "knob", key: "target_lufs", label: "Livello", min: -36, max: -6, step: 1, unit: "LUFS", def: -16 }],
    foot: () => "Porta ogni suono allo stesso volume percepito. Vale dal prossimo suono che parte.",
  },
  voice: {
    name: "Voce",
    short: "VOCE",
    controls: [{ type: "knob", key: "mix", label: "Mix", min: 0, max: 100, step: 1, unit: "%", def: 100 }],
    foot: () => "Si sceglie e si combina nella scheda Voce.",
  },
  limiter: {
    name: "Limiter",
    short: "LIM",
    controls: [{ type: "knob", key: "ceiling_db", label: "Tetto", min: -24, max: 0, step: 0.5, unit: "dBFS", def: -1 }],
    foot: () => "Niente supera questo livello: in chat nessuno si ritrova le orecchie rotte.",
  },
};

export const fmtDb = (v: number, digits = 1) =>
  (v > 0 ? "+" : v < 0 ? "−" : "") + Math.abs(v).toFixed(digits).replace(".", ",");

export const fmtNum = (v: number) => {
  const s = Number.isInteger(v) ? String(v) : v.toFixed(1).replace(".", ",");
  return s.replace("-", "−");
};
