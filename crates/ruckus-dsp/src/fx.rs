//! Gli effetti di un canale e la catena che li mette in fila.
//!
//! Ogni effetto ha i suoi parametri serializzabili ([`FxParams`]) e un processore
//! con lo stato interno. Cambiare i parametri non alloca: si può fare dal thread audio.

use serde::{Deserialize, Serialize};

use crate::biquad::{Coeffs, State};
use crate::util::{db_to_lin, lin_to_db, time_coeff};
use crate::voice::{VoiceColor, VoiceFx, VoicePreset, VoiceSettings, VoiceSpace, VoiceTone, VoiceVocoder};
use crate::SAMPLE_RATE;

const SR: f32 = SAMPLE_RATE as f32;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum DenoiseMode {
    /// RNNoise da solo: toglie ventole, tastiera, ronzii.
    Light,
    /// RNNoise più un'attenuazione extra quando non stai parlando.
    Strong,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum FxKind {
    Denoise,
    Gate,
    Eq,
    Compressor,
    Ducking,
    Normalize,
    Limiter,
    Voice,
}

/// Parametri di un effetto. In JSON: `{"kind":"gate","threshold_db":-42,"release_ms":120}`.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FxParams {
    Denoise {
        mode: DenoiseMode,
    },
    Gate {
        threshold_db: f32,
        release_ms: f32,
    },
    Eq {
        low_db: f32,
        mid_db: f32,
        high_db: f32,
    },
    /// `amount` da 0 a 100: una manopola sola che regola soglia, rapporto e guadagno.
    Compressor {
        amount: f32,
    },
    /// Abbassa il canale mentre il microfono parla.
    Ducking {
        depth_db: f32,
    },
    /// Usato dalla soundboard: porta ogni suono allo stesso volume percepito.
    Normalize {
        target_lufs: f32,
    },
    Limiter {
        ceiling_db: f32,
    },
    /// Trasformazione della voce (voice mod). `mix` 0..100, `pitch` in semitoni per il preset personalizzato.
    Voice {
        #[serde(default)]
        tone: VoiceTone,
        #[serde(default)]
        vocoder: VoiceVocoder,
        #[serde(default)]
        color: VoiceColor,
        #[serde(default)]
        space: VoiceSpace,
        mix: f32,
        pitch: f32,
        /// Solo per leggere le impostazioni della prima versione; non viene più salvato.
        #[serde(default, skip_serializing)]
        preset: Option<VoicePreset>,
    },
}

impl FxParams {
    pub fn kind(&self) -> FxKind {
        match self {
            FxParams::Denoise { .. } => FxKind::Denoise,
            FxParams::Gate { .. } => FxKind::Gate,
            FxParams::Eq { .. } => FxKind::Eq,
            FxParams::Compressor { .. } => FxKind::Compressor,
            FxParams::Ducking { .. } => FxKind::Ducking,
            FxParams::Normalize { .. } => FxKind::Normalize,
            FxParams::Limiter { .. } => FxKind::Limiter,
            FxParams::Voice { .. } => FxKind::Voice,
        }
    }

    /// Riporta i valori dentro intervalli sensati (arrivano dalla UI o da un file a mano).
    pub fn clamped(self) -> Self {
        match self {
            FxParams::Gate { threshold_db, release_ms } => {
                FxParams::Gate { threshold_db: threshold_db.clamp(-80.0, 0.0), release_ms: release_ms.clamp(5.0, 2000.0) }
            }
            FxParams::Eq { low_db, mid_db, high_db } => {
                FxParams::Eq { low_db: low_db.clamp(-12.0, 12.0), mid_db: mid_db.clamp(-12.0, 12.0), high_db: high_db.clamp(-12.0, 12.0) }
            }
            FxParams::Compressor { amount } => FxParams::Compressor { amount: amount.clamp(0.0, 100.0) },
            FxParams::Ducking { depth_db } => FxParams::Ducking { depth_db: depth_db.clamp(-40.0, 0.0) },
            FxParams::Normalize { target_lufs } => FxParams::Normalize { target_lufs: target_lufs.clamp(-36.0, -6.0) },
            FxParams::Limiter { ceiling_db } => FxParams::Limiter { ceiling_db: ceiling_db.clamp(-24.0, 0.0) },
            FxParams::Voice { tone, vocoder, color, space, mix, pitch, preset } => {
                // Impostazioni vecchie: un preset solo -> gruppi.
                let v = match preset {
                    Some(p) => p.to_settings(),
                    None => VoiceSettings { tone, vocoder, color, space },
                };
                FxParams::Voice {
                    tone: v.tone,
                    vocoder: v.vocoder,
                    color: v.color,
                    space: v.space,
                    mix: mix.clamp(0.0, 100.0),
                    pitch: pitch.clamp(-12.0, 12.0),
                    preset: None,
                }
            }
            p @ FxParams::Denoise { .. } => p,
        }
    }
}

/// Un effetto nella catena: acceso/spento più i parametri.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct FxSlot {
    pub on: bool,
    #[serde(flatten)]
    pub params: FxParams,
}

impl FxSlot {
    pub fn new(on: bool, params: FxParams) -> Self {
        Self { on, params }
    }
}

/// Informazioni che arrivano da altri canali (per ora solo il livello della voce, per il ducking).
#[derive(Clone, Copy, Debug, Default)]
pub struct Sidechain {
    /// Inviluppo di picco lineare dei canali voce, dopo i loro effetti.
    pub voice_level: f32,
}

// ---------------------------------------------------------------------------
// Denoise (RNNoise via nnnoiseless)
// ---------------------------------------------------------------------------

const FRAME: usize = nnnoiseless::DenoiseState::FRAME_SIZE; // 480 campioni = 10 ms

pub struct Denoiser {
    state: Box<nnnoiseless::DenoiseState<'static>>,
    inbuf: [f32; FRAME],
    outbuf: [f32; FRAME],
    scratch: [f32; FRAME],
    pos: usize,
    mode: DenoiseMode,
    vad: f32,
    extra_gain: f32,
    extra_coeff: f32,
}

impl Denoiser {
    fn new(mode: DenoiseMode) -> Self {
        Self {
            state: nnnoiseless::DenoiseState::new(),
            inbuf: [0.0; FRAME],
            outbuf: [0.0; FRAME],
            scratch: [0.0; FRAME],
            pos: 0,
            mode,
            vad: 0.0,
            extra_gain: 1.0,
            extra_coeff: time_coeff(40.0, SR),
        }
    }

    /// Latenza aggiunta in campioni.
    pub const LATENCY: usize = FRAME;

    fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        for i in 0..l.len() {
            // RNNoise lavora in mono e si aspetta campioni nella scala di un i16.
            let mid = (l[i] + r[i]) * 0.5;
            self.inbuf[self.pos] = mid * 32768.0;
            let mut y = self.outbuf[self.pos] / 32768.0;
            if self.mode == DenoiseMode::Strong {
                let target = if self.vad < 0.35 { 0.08 } else { 1.0 };
                self.extra_gain = target + (self.extra_gain - target) * self.extra_coeff;
                y *= self.extra_gain;
            }
            l[i] = y;
            r[i] = y;
            self.pos += 1;
            if self.pos == FRAME {
                self.pos = 0;
                self.vad = self.state.process_frame(&mut self.scratch, &self.inbuf);
                self.outbuf.copy_from_slice(&self.scratch);
            }
        }
    }

    pub fn voice_probability(&self) -> f32 {
        self.vad
    }
}

// ---------------------------------------------------------------------------
// Noise gate
// ---------------------------------------------------------------------------

pub struct Gate {
    threshold_db: f32,
    env: f32,
    env_release: f32,
    gain: f32,
    attack: f32,
    release: f32,
    hold_samples: u32,
    hold_left: u32,
    open: bool,
}

impl Gate {
    const HYSTERESIS_DB: f32 = 4.0;
    const FLOOR: f32 = 0.0;

    fn new(threshold_db: f32, release_ms: f32) -> Self {
        let mut g = Self {
            threshold_db,
            env: 0.0,
            env_release: time_coeff(40.0, SR),
            gain: 0.0,
            attack: time_coeff(1.0, SR),
            release: 0.0,
            hold_samples: (0.08 * SR) as u32,
            hold_left: 0,
            open: false,
        };
        g.set(threshold_db, release_ms);
        g
    }

    fn set(&mut self, threshold_db: f32, release_ms: f32) {
        self.threshold_db = threshold_db;
        self.release = time_coeff(release_ms, SR);
    }

    fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let open_lin = db_to_lin(self.threshold_db);
        let close_lin = db_to_lin(self.threshold_db - Self::HYSTERESIS_DB);
        for i in 0..l.len() {
            let x = l[i].abs().max(r[i].abs());
            self.env = if x > self.env { x } else { x + (self.env - x) * self.env_release };
            if self.env >= open_lin {
                self.open = true;
                self.hold_left = self.hold_samples;
            } else if self.env < close_lin {
                if self.hold_left > 0 {
                    self.hold_left -= 1;
                } else {
                    self.open = false;
                }
            }
            let (target, coeff) = if self.open { (1.0, self.attack) } else { (Self::FLOOR, self.release) };
            self.gain = target + (self.gain - target) * coeff;
            l[i] *= self.gain;
            r[i] *= self.gain;
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }
}

// ---------------------------------------------------------------------------
// EQ a 3 bande
// ---------------------------------------------------------------------------

pub struct Eq3 {
    coeffs: [Coeffs; 3],
    state: [[State; 3]; 2],
}

impl Eq3 {
    pub const LOW_HZ: f32 = 120.0;
    pub const MID_HZ: f32 = 1200.0;
    pub const HIGH_HZ: f32 = 6000.0;

    fn new(low: f32, mid: f32, high: f32) -> Self {
        let mut e = Self { coeffs: [Coeffs::IDENTITY; 3], state: Default::default() };
        e.set(low, mid, high);
        e
    }

    fn set(&mut self, low: f32, mid: f32, high: f32) {
        self.coeffs =
            [Coeffs::low_shelf(Self::LOW_HZ, low, SR), Coeffs::peaking(Self::MID_HZ, 0.8, mid, SR), Coeffs::high_shelf(Self::HIGH_HZ, high, SR)];
    }

    fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        for (ch, buf) in [l, r].into_iter().enumerate() {
            let st = &mut self.state[ch];
            for x in buf.iter_mut() {
                let mut y = *x;
                for (state, c) in st.iter_mut().zip(self.coeffs.iter()) {
                    y = state.run(c, y);
                }
                *x = y;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Compressore a una manopola
// ---------------------------------------------------------------------------

pub struct Compressor {
    threshold_db: f32,
    ratio: f32,
    makeup: f32,
    env_db: f32,
    attack: f32,
    release: f32,
}

impl Compressor {
    const KNEE_DB: f32 = 6.0;

    fn new(amount: f32) -> Self {
        let mut c = Self { threshold_db: 0.0, ratio: 1.0, makeup: 1.0, env_db: 0.0, attack: time_coeff(5.0, SR), release: time_coeff(150.0, SR) };
        c.set(amount);
        c
    }

    fn set(&mut self, amount: f32) {
        let a = (amount / 100.0).clamp(0.0, 1.0);
        self.threshold_db = -10.0 - 22.0 * a;
        self.ratio = 1.0 + 5.0 * a;
        // Recupera circa metà della riduzione che avremmo su un segnale a -10 dBFS.
        let reduction_at_ref = Self::reduction(-10.0, self.threshold_db, self.ratio);
        self.makeup = db_to_lin(reduction_at_ref * 0.5);
    }

    /// Quanti dB togliere per un livello d'ingresso dato (ginocchio morbido).
    fn reduction(level_db: f32, thr: f32, ratio: f32) -> f32 {
        let over = level_db - thr;
        let k = Self::KNEE_DB;
        if over <= -k / 2.0 {
            0.0
        } else if over >= k / 2.0 {
            over * (1.0 - 1.0 / ratio)
        } else {
            let x = over + k / 2.0;
            (1.0 - 1.0 / ratio) * x * x / (2.0 * k)
        }
    }

    fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        for i in 0..l.len() {
            let level = lin_to_db(l[i].abs().max(r[i].abs()));
            let coeff = if level > self.env_db { self.attack } else { self.release };
            self.env_db = level + (self.env_db - level) * coeff;
            let g = db_to_lin(-Self::reduction(self.env_db, self.threshold_db, self.ratio)) * self.makeup;
            l[i] *= g;
            r[i] *= g;
        }
    }
}

// ---------------------------------------------------------------------------
// Ducking
// ---------------------------------------------------------------------------

pub struct Ducker {
    depth: f32,
    gain: f32,
    attack: f32,
    release: f32,
}

impl Ducker {
    /// Sopra questo livello consideriamo che stai parlando.
    const VOICE_THRESHOLD: f32 = 0.0158; // -36 dBFS

    fn new(depth_db: f32) -> Self {
        Self { depth: db_to_lin(depth_db), gain: 1.0, attack: time_coeff(15.0, SR), release: time_coeff(350.0, SR) }
    }

    fn set(&mut self, depth_db: f32) {
        self.depth = db_to_lin(depth_db);
    }

    fn process(&mut self, l: &mut [f32], r: &mut [f32], sc: &Sidechain) {
        let talking = sc.voice_level > Self::VOICE_THRESHOLD;
        let (target, coeff) = if talking { (self.depth, self.attack) } else { (1.0, self.release) };
        for i in 0..l.len() {
            self.gain = target + (self.gain - target) * coeff;
            l[i] *= self.gain;
            r[i] *= self.gain;
        }
    }
}

// ---------------------------------------------------------------------------
// Limiter
// ---------------------------------------------------------------------------

pub struct Limiter {
    ceiling: f32,
    gain: f32,
    release: f32,
}

impl Limiter {
    fn new(ceiling_db: f32) -> Self {
        Self { ceiling: db_to_lin(ceiling_db), gain: 1.0, release: time_coeff(80.0, SR) }
    }

    fn set(&mut self, ceiling_db: f32) {
        self.ceiling = db_to_lin(ceiling_db);
    }

    fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let c = self.ceiling;
        for i in 0..l.len() {
            let peak = l[i].abs().max(r[i].abs());
            let needed = if peak > c { c / peak } else { 1.0 };
            self.gain = if needed < self.gain { needed } else { needed + (self.gain - needed) * self.release };
            l[i] = (l[i] * self.gain).clamp(-c, c);
            r[i] = (r[i] * self.gain).clamp(-c, c);
        }
    }
}

// ---------------------------------------------------------------------------
// Catena
// ---------------------------------------------------------------------------

pub enum Processor {
    Denoise(Box<Denoiser>),
    Gate(Gate),
    Eq(Eq3),
    Compressor(Compressor),
    Ducking(Ducker),
    Normalize,
    Limiter(Limiter),
    Voice(Box<VoiceFx>),
}

impl Processor {
    fn new(p: &FxParams) -> Self {
        match *p {
            FxParams::Denoise { mode } => Processor::Denoise(Box::new(Denoiser::new(mode))),
            FxParams::Gate { threshold_db, release_ms } => Processor::Gate(Gate::new(threshold_db, release_ms)),
            FxParams::Eq { low_db, mid_db, high_db } => Processor::Eq(Eq3::new(low_db, mid_db, high_db)),
            FxParams::Compressor { amount } => Processor::Compressor(Compressor::new(amount)),
            FxParams::Ducking { depth_db } => Processor::Ducking(Ducker::new(depth_db)),
            FxParams::Normalize { .. } => Processor::Normalize,
            FxParams::Limiter { ceiling_db } => Processor::Limiter(Limiter::new(ceiling_db)),
            FxParams::Voice { tone, vocoder, color, space, mix, pitch, .. } => {
                Processor::Voice(Box::new(VoiceFx::new(VoiceSettings { tone, vocoder, color, space }, mix, pitch)))
            }
        }
    }

    /// Aggiorna i parametri senza allocare. Ritorna `false` se il tipo non coincide.
    fn update(&mut self, p: &FxParams) -> bool {
        match (self, *p) {
            (Processor::Denoise(d), FxParams::Denoise { mode }) => d.mode = mode,
            (Processor::Gate(g), FxParams::Gate { threshold_db, release_ms }) => g.set(threshold_db, release_ms),
            (Processor::Eq(e), FxParams::Eq { low_db, mid_db, high_db }) => e.set(low_db, mid_db, high_db),
            (Processor::Compressor(c), FxParams::Compressor { amount }) => c.set(amount),
            (Processor::Ducking(d), FxParams::Ducking { depth_db }) => d.set(depth_db),
            (Processor::Normalize, FxParams::Normalize { .. }) => {}
            (Processor::Limiter(l), FxParams::Limiter { ceiling_db }) => l.set(ceiling_db),
            (Processor::Voice(v), FxParams::Voice { tone, vocoder, color, space, mix, pitch, .. }) => {
                v.set(VoiceSettings { tone, vocoder, color, space }, mix, pitch)
            }
            _ => return false,
        }
        true
    }

    fn process(&mut self, l: &mut [f32], r: &mut [f32], sc: &Sidechain) {
        match self {
            Processor::Denoise(d) => d.process(l, r),
            Processor::Gate(g) => g.process(l, r),
            Processor::Eq(e) => e.process(l, r),
            Processor::Compressor(c) => c.process(l, r),
            Processor::Ducking(d) => d.process(l, r, sc),
            Processor::Normalize => {}
            Processor::Limiter(lim) => lim.process(l, r),
            Processor::Voice(v) => v.process(l, r),
        }
    }
}

/// La catena di effetti di un canale, in ordine.
pub struct Chain {
    slots: Vec<(FxSlot, Processor)>,
}

impl Chain {
    pub fn new(slots: &[FxSlot]) -> Self {
        Self {
            slots: slots
                .iter()
                .map(|s| {
                    let s = FxSlot { on: s.on, params: s.params.clamped() };
                    (s, Processor::new(&s.params))
                })
                .collect(),
        }
    }

    pub fn slots(&self) -> impl Iterator<Item = &FxSlot> {
        self.slots.iter().map(|(s, _)| s)
    }

    /// Cambia acceso/spento e parametri di un effetto senza allocare.
    /// Ritorna `false` se l'indice non esiste o il tipo è diverso: in quel caso va ricostruita la catena.
    pub fn update_slot(&mut self, index: usize, slot: FxSlot) -> bool {
        let Some((cur, proc_)) = self.slots.get_mut(index) else { return false };
        let params = slot.params.clamped();
        if !proc_.update(&params) {
            return false;
        }
        *cur = FxSlot { on: slot.on, params };
        true
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32], sc: &Sidechain) {
        debug_assert_eq!(l.len(), r.len());
        for (slot, p) in self.slots.iter_mut() {
            if slot.on {
                p.process(l, r, sc);
            }
        }
    }

    /// Stato del gate (se c'è ed è acceso), per la spia nella UI.
    pub fn gate_open(&self) -> Option<bool> {
        self.slots.iter().find_map(|(s, p)| match p {
            Processor::Gate(g) if s.on => Some(g.is_open()),
            _ => None,
        })
    }

    /// Parametri di normalizzazione, se l'effetto è acceso.
    pub fn normalize_target(&self) -> Option<f32> {
        self.slots.iter().find_map(|(s, _)| match s.params {
            FxParams::Normalize { target_lufs } if s.on => Some(target_lufs),
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f32, amp: f32, n: usize) -> Vec<f32> {
        (0..n).map(|i| amp * (2.0 * std::f32::consts::PI * freq * i as f32 / SR).sin()).collect()
    }

    fn peak(x: &[f32]) -> f32 {
        x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
    }

    fn run(chain: &mut Chain, input: &[f32], sc: Sidechain) -> Vec<f32> {
        let mut l = input.to_vec();
        let mut r = input.to_vec();
        for (cl, cr) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
            chain.process(cl, cr, &sc);
        }
        l
    }

    #[test]
    fn json_shape() {
        let s = FxSlot::new(true, FxParams::Gate { threshold_db: -42.0, release_ms: 120.0 });
        let j = serde_json::to_string(&s).unwrap();
        assert_eq!(j, r#"{"on":true,"kind":"gate","threshold_db":-42.0,"release_ms":120.0}"#);
        let back: FxSlot = serde_json::from_str(&j).unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn gate_closes_on_quiet_and_opens_on_loud() {
        let mut c = Chain::new(&[FxSlot::new(true, FxParams::Gate { threshold_db: -40.0, release_ms: 50.0 })]);
        let quiet = run(&mut c, &sine(300.0, db_to_lin(-55.0), 48_000), Sidechain::default());
        assert!(peak(&quiet[24_000..]) < 1e-4, "il gate deve chiudere sul rumore");
        assert_eq!(c.gate_open(), Some(false));
        let loud = run(&mut c, &sine(300.0, db_to_lin(-20.0), 48_000), Sidechain::default());
        assert!(peak(&loud[4_800..]) > 0.09, "il gate deve aprire sulla voce");
        assert_eq!(c.gate_open(), Some(true));
    }

    #[test]
    fn limiter_never_exceeds_ceiling() {
        let mut c = Chain::new(&[FxSlot::new(true, FxParams::Limiter { ceiling_db: -1.0 })]);
        let out = run(&mut c, &sine(440.0, 2.0, 48_000), Sidechain::default());
        assert!(peak(&out) <= db_to_lin(-1.0) + 1e-6);
    }

    #[test]
    fn compressor_reduces_dynamic_range() {
        let mut c = Chain::new(&[FxSlot::new(true, FxParams::Compressor { amount: 80.0 })]);
        let loud = peak(&run(&mut c, &sine(200.0, db_to_lin(-3.0), 48_000), Sidechain::default())[24_000..]);
        let mut c = Chain::new(&[FxSlot::new(true, FxParams::Compressor { amount: 80.0 })]);
        let soft = peak(&run(&mut c, &sine(200.0, db_to_lin(-30.0), 48_000), Sidechain::default())[24_000..]);
        let in_range = 27.0;
        let out_range = lin_to_db(loud) - lin_to_db(soft);
        assert!(out_range < in_range - 8.0, "range in uscita {out_range} dB");
    }

    #[test]
    fn ducking_follows_voice() {
        let mut c = Chain::new(&[FxSlot::new(true, FxParams::Ducking { depth_db: -12.0 })]);
        let x = sine(500.0, 0.5, 48_000);
        let talking = run(&mut c, &x, Sidechain { voice_level: 0.2 });
        assert!((lin_to_db(peak(&talking[24_000..])) - (lin_to_db(0.5) - 12.0)).abs() < 0.5);
        run(&mut c, &x, Sidechain { voice_level: 0.0 });
        let silent = run(&mut c, &x, Sidechain { voice_level: 0.0 });
        assert!((peak(&silent[40_000..]) - 0.5).abs() < 0.01);
    }

    #[test]
    fn eq_boosts_lows() {
        let mut c = Chain::new(&[FxSlot::new(true, FxParams::Eq { low_db: 9.0, mid_db: 0.0, high_db: 0.0 })]);
        let out = run(&mut c, &sine(60.0, 0.1, 48_000), Sidechain::default());
        let gain = lin_to_db(peak(&out[24_000..]) / 0.1);
        assert!(gain > 7.0 && gain < 10.0, "guadagno a 60 Hz: {gain}");
    }

    #[test]
    fn old_voice_preset_is_converted() {
        let old: FxSlot = serde_json::from_str(r#"{"on":true,"kind":"voice","preset":"tetris","mix":80.0,"pitch":0.0}"#).unwrap();
        let FxParams::Voice { vocoder, tone, preset, mix, .. } = old.params.clamped() else { panic!() };
        assert_eq!((vocoder, tone, preset, mix), (VoiceVocoder::Tetris, VoiceTone::Normale, None, 80.0));
        let j = serde_json::to_string(&FxSlot::new(true, old.params.clamped())).unwrap();
        assert!(!j.contains("preset") && j.contains(r#""vocoder":"tetris""#), "{j}");
    }

    #[test]
    fn removed_vocoder_falls_back_to_none() {
        let j = r#"{"on":true,"kind":"voice","tone":"normale","vocoder":"faccetta_nera","color":"nessuno","mix":100.0,"pitch":0.0}"#;
        let slot: FxSlot = serde_json::from_str(j).unwrap();
        let FxParams::Voice { vocoder, .. } = slot.params else { panic!() };
        assert_eq!(vocoder, VoiceVocoder::Nessuno);
    }

    #[test]
    fn unknown_voice_values_do_not_break_settings() {
        // Valori salvati da un'altra versione (o da una build locale con varianti in più).
        let j = r#"{"on":true,"kind":"voice","tone":"falsetto","vocoder":"gangster_triads","color":"vhs","space":"stadio","mix":100.0,"pitch":0.0}"#;
        let slot: FxSlot = serde_json::from_str(j).unwrap();
        let FxParams::Voice { tone, vocoder, color, space, .. } = slot.params else { panic!() };
        assert_eq!((tone, vocoder, color, space), (VoiceTone::Normale, VoiceVocoder::Nessuno, VoiceColor::Nessuno, VoiceSpace::Nessuno));
        let full: FxSlot = serde_json::from_str(&j.replace("gangster_triads", "gangster_full")).unwrap();
        let FxParams::Voice { vocoder, .. } = full.params else { panic!() };
        assert_eq!(vocoder, VoiceVocoder::GangsterFull);
    }

    #[test]
    fn update_slot_keeps_type() {
        let mut c = Chain::new(&[FxSlot::new(true, FxParams::Gate { threshold_db: -40.0, release_ms: 50.0 })]);
        assert!(c.update_slot(0, FxSlot::new(false, FxParams::Gate { threshold_db: -30.0, release_ms: 100.0 })));
        assert!(!c.update_slot(0, FxSlot::new(true, FxParams::Limiter { ceiling_db: -1.0 })));
        assert!(!c.update_slot(5, FxSlot::new(true, FxParams::Limiter { ceiling_db: -1.0 })));
        assert!(!c.slots().next().unwrap().on);
    }

    #[test]
    fn denoise_reduces_white_noise() {
        // Rumore bianco pseudo-casuale a -30 dBFS: RNNoise deve abbassarlo parecchio.
        let mut seed = 1u32;
        let noise: Vec<f32> = (0..96_000)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0) * db_to_lin(-30.0)
            })
            .collect();
        let rms = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
        let reduction = |mode| {
            let mut c = Chain::new(&[FxSlot::new(true, FxParams::Denoise { mode })]);
            let out = run(&mut c, &noise, Sidechain::default());
            lin_to_db(rms(&noise[48_000..])) - lin_to_db(rms(&out[48_000..]))
        };
        let light = reduction(DenoiseMode::Light);
        let strong = reduction(DenoiseMode::Strong);
        assert!(light > 4.0, "leggera: {light} dB");
        assert!(strong > light + 10.0, "forte: {strong} dB, leggera: {light} dB");
    }
}
