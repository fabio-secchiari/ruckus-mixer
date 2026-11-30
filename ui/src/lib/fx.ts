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
