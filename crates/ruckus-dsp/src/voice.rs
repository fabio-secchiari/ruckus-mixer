//! Trasformazione della voce in stile "voice mod": tono, eco, robot, vocoder su melodia.
//!
//! Tutto è allocato alla creazione: cambiare preset o parametri dal thread audio non alloca.
//! Lavora in mono (la voce lo è) e scrive lo stesso segnale sui due canali.

use std::f32::consts::{PI, TAU};

use serde::{Deserialize, Serialize};

use crate::biquad::{Coeffs, State};
use crate::SAMPLE_RATE;

const SR: f32 = SAMPLE_RATE as f32;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum VoicePreset {
    /// Voce più acuta con le frequenze alte in evidenza.
    #[default]
    Femminile,
    /// Voce più grave e piena.
    Maschile,
    Scoiattolo,
    Demone,
    Robot,
    Alieno,
    Radio,
    Caverna,
    Eco,
    /// Vocoder sulla melodia di Korobeiniki (il tema di Tetris, canto popolare di pubblico dominio).
    Tetris,
    /// Vocoder su un coro di accordi minori, nello stile dei vocoder "gangster".
    Gangster,
    /// Solo cambio di tono, regolabile con la manopola.
    Personalizzato,
    /// Autotune "stupido" alla Voicemod: correzione istantanea su una scala pentatonica,
    /// con una seconda voce una quinta sopra. Parli e sembra che canti.
    Autotune,
}

impl VoicePreset {
    pub const ALL: [VoicePreset; 13] = [
        VoicePreset::Femminile,
        VoicePreset::Maschile,
        VoicePreset::Scoiattolo,
        VoicePreset::Demone,
        VoicePreset::Robot,
        VoicePreset::Alieno,
        VoicePreset::Radio,
        VoicePreset::Caverna,
        VoicePreset::Eco,
        VoicePreset::Tetris,
        VoicePreset::Gangster,
        VoicePreset::Personalizzato,
        VoicePreset::Autotune,
    ];
}

// ---------------------------------------------------------------------------
// Cambio di tono: due letture da una linea di ritardo che scorre a velocità diversa,
// con dissolvenza incrociata (pitch shifter "a effetto Doppler"). Latenza ~25 ms.
// ---------------------------------------------------------------------------

const PS_LEN: usize = 8192;
const PS_MASK: usize = PS_LEN - 1;

struct PitchShifter {
    buf: Vec<f32>,
    w: usize,
    phase: f32,
    ratio: f32,
    window: f32,
}

impl PitchShifter {
    fn new() -> Self {
        Self { buf: vec![0.0; PS_LEN], w: 0, phase: 0.0, ratio: 1.0, window: 0.05 * SR }
    }

    fn set_semitones(&mut self, st: f32) {
        self.ratio = 2f32.powf(st / 12.0);
    }

    fn reset(&mut self) {
        self.buf.fill(0.0);
        self.phase = 0.0;
    }

    #[inline]
    fn read(&self, delay: f32) -> f32 {
        let pos = (self.w as f32 - delay).rem_euclid(PS_LEN as f32);
        let i = pos as usize;
        let f = pos - i as f32;
        let a = self.buf[i & PS_MASK];
        let b = self.buf[(i + 1) & PS_MASK];
        a + (b - a) * f
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        self.buf[self.w] = x;
        // Il ritardo cambia di (1 - ratio) campioni ogni campione: la lettura avanza a velocità `ratio`.
        self.phase += (1.0 - self.ratio) / self.window;
        self.phase -= self.phase.floor();
        let p2 = (self.phase + 0.5).fract();
        let g1 = (PI * self.phase).sin().powi(2);
        let g2 = (PI * p2).sin().powi(2); // g1 + g2 = 1
        let y = self.read(self.phase * self.window + 2.0) * g1 + self.read(p2 * self.window + 2.0) * g2;
        self.w = (self.w + 1) & PS_MASK;
        y
    }
}

// ---------------------------------------------------------------------------
// Autotune: stima della nota con YIN su segnale sottocampionato a 12 kHz, poi
// cambio di tono istantaneo verso la nota più vicina della scala pentatonica di Do
// (salti grandi = effetto "canto robotico" esagerato).
// ---------------------------------------------------------------------------

const AT_DECIM: usize = 4; // 48 kHz -> 12 kHz
const AT_SR: f32 = SR / AT_DECIM as f32;
const AT_WIN: usize = 512; // ~43 ms di analisi
const AT_HOP: usize = 96; // una stima ogni 8 ms
const AT_MAX_TAU: usize = 172; // ~70 Hz
const AT_MIN_TAU: usize = 15; // ~800 Hz

struct AutoTune {
    lp: Coeffs,
    lp_s: [State; 2],
    buf: Vec<f32>,
    pos: usize,
    decim: usize,
    since_hop: usize,
    diff: Vec<f32>,
    target_ratio: f32,
    ratio: f32,
    smooth: f32,
}

impl AutoTune {
    fn new() -> Self {
        Self {
            lp: Coeffs::lowpass(2500.0, 0.7, SR),
            lp_s: [State::default(); 2],
            buf: vec![0.0; AT_WIN * 2],
            pos: 0,
            decim: 0,
            since_hop: 0,
            diff: vec![0.0; AT_MAX_TAU + 2],
            target_ratio: 1.0,
            ratio: 1.0,
            // Correzione praticamente istantanea (~1 ms): è quella che dà l'effetto a scalini.
            smooth: (-1.0 / (0.001 * SR)).exp(),
        }
    }

    fn reset(&mut self) {
        self.lp_s = [State::default(); 2];
        self.buf.fill(0.0);
        self.target_ratio = 1.0;
        self.ratio = 1.0;
    }

    /// Frequenza fondamentale (Hz) delle ultime `AT_WIN` frazioni, o `None` se non è voce intonata.
    fn detect(&mut self) -> Option<f32> {
        let n = self.buf.len();
        let at = |i: usize| self.buf[(self.pos + n - AT_WIN - AT_MAX_TAU + i) % n];
        let energy: f32 = (0..AT_WIN).map(|i| at(i) * at(i)).sum();
        if energy < 1e-4 {
            return None;
        }
        let w = AT_WIN - AT_MAX_TAU;
        self.diff[0] = 1.0;
        let mut running = 0.0;
        for (tau, slot) in self.diff.iter_mut().enumerate().take(AT_MAX_TAU + 1).skip(1) {
            let mut d = 0.0;
            for j in 0..w {
                let e = at(j) - at(j + tau);
                d += e * e;
            }
            running += d;
            *slot = if running > 0.0 { d * tau as f32 / running } else { 1.0 };
        }
        // Primo minimo sotto soglia (YIN), poi interpolazione parabolica.
        let mut tau = AT_MIN_TAU;
        while tau < AT_MAX_TAU {
            if self.diff[tau] < 0.15 {
                while tau + 1 < AT_MAX_TAU && self.diff[tau + 1] < self.diff[tau] {
                    tau += 1;
                }
                let (a, b, c) = (self.diff[tau - 1], self.diff[tau], self.diff[tau + 1]);
                let den = a - 2.0 * b + c;
                let shift = if den.abs() > 1e-9 { 0.5 * (a - c) / den } else { 0.0 };
                return Some(AT_SR / (tau as f32 + shift));
            }
            tau += 1;
        }
        None
    }

    /// Aggiorna la stima con un campione; ritorna il rapporto di tono da applicare ora.
    #[inline]
    fn feed(&mut self, x: f32) -> f32 {
        let [s0, s1] = &mut self.lp_s;
        let y = s1.run(&self.lp, s0.run(&self.lp, x));
        self.decim += 1;
        if self.decim == AT_DECIM {
            self.decim = 0;
            let n = self.buf.len();
            self.buf[self.pos] = y;
            self.pos = (self.pos + 1) % n;
            self.since_hop += 1;
            if self.since_hop >= AT_HOP {
                self.since_hop = 0;
                self.target_ratio = match self.detect() {
                    Some(f) => {
                        let midi = 69.0 + 12.0 * (f / 440.0).log2();
                        2f32.powf((nearest_pentatonic(midi) - midi) / 12.0)
                    }
                    None => 1.0,
                };
            }
        }
        self.ratio = self.target_ratio + (self.ratio - self.target_ratio) * self.smooth;
        self.ratio
    }
}

/// Nota più vicina della pentatonica maggiore di Do (Do Re Mi Sol La).
fn nearest_pentatonic(midi: f32) -> f32 {
    const DEGREES: [f32; 5] = [0.0, 2.0, 4.0, 7.0, 9.0];
    let octave = (midi / 12.0).floor() * 12.0;
    let mut best = midi.round();
    let mut dist = f32::MAX;
    for o in [-12.0, 0.0, 12.0] {
        for d in DEGREES {
            let n = octave + o + d;
            if (n - midi).abs() < dist {
                dist = (n - midi).abs();
                best = n;
            }
        }
    }
    best
}

// ---------------------------------------------------------------------------
// Eco e riverbero
// ---------------------------------------------------------------------------

struct Echo {
    buf: Vec<f32>,
    w: usize,
    delay: usize,
    feedback: f32,
    damp_state: f32,
}

impl Echo {
    fn new() -> Self {
        Self { buf: vec![0.0; SAMPLE_RATE as usize], w: 0, delay: 16_800, feedback: 0.45, damp_state: 0.0 }
    }

    fn set(&mut self, ms: f32, feedback: f32) {
        self.delay = ((ms * 0.001 * SR) as usize).clamp(1, self.buf.len() - 1);
        self.feedback = feedback;
    }

    fn reset(&mut self) {
        self.buf.fill(0.0);
        self.damp_state = 0.0;
    }

    /// Ritorna solo le ripetizioni (senza il segnale diretto).
    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let len = self.buf.len();
        let d = self.buf[(self.w + len - self.delay) % len];
        // Ogni ripetizione un po' più cupa, come un'eco vera.
        self.damp_state += (d - self.damp_state) * 0.35;
        self.buf[self.w] = x + self.damp_state * self.feedback;
        self.w = (self.w + 1) % len;
        d
    }
}

struct Comb {
    buf: Vec<f32>,
    i: usize,
    store: f32,
}

struct Allpass {
    buf: Vec<f32>,
    i: usize,
}

/// Riverbero Schroeder/Freeverb in mono.
struct Reverb {
    combs: Vec<Comb>,
    allpasses: Vec<Allpass>,
    feedback: f32,
}

impl Reverb {
    fn new() -> Self {
        let scale = SR / 44_100.0;
        let combs =
            [1116, 1188, 1277, 1356, 1422, 1491].iter().map(|&n| Comb { buf: vec![0.0; (n as f32 * scale) as usize], i: 0, store: 0.0 }).collect();
        let allpasses = [556, 441, 341].iter().map(|&n| Allpass { buf: vec![0.0; (n as f32 * scale) as usize], i: 0 }).collect();
        Self { combs, allpasses, feedback: 0.84 }
    }

    fn reset(&mut self) {
        for c in &mut self.combs {
            c.buf.fill(0.0);
            c.store = 0.0;
        }
        for a in &mut self.allpasses {
            a.buf.fill(0.0);
        }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let input = x * 0.015;
        let mut out = 0.0;
        for c in &mut self.combs {
            let y = c.buf[c.i];
            c.store = y * 0.8 + c.store * 0.2;
            c.buf[c.i] = input + c.store * self.feedback;
            c.i = (c.i + 1) % c.buf.len();
            out += y;
        }
        for a in &mut self.allpasses {
            let b = a.buf[a.i];
            a.buf[a.i] = out + b * 0.5;
            out = b - out;
            a.i = (a.i + 1) % a.buf.len();
        }
        out
    }
}

// ---------------------------------------------------------------------------
// Vocoder: la voce dà la forma (inviluppo per banda), un sintetizzatore dà le note.
// ---------------------------------------------------------------------------

const BANDS: usize = 20;
const MAX_NOTES: usize = 5;

/// Un passo della sequenza: note MIDI (0 = nessuna) e durata in battiti.
#[derive(Clone, Copy)]
struct Step {
    notes: [u8; MAX_NOTES],
    beats: f32,
}

const fn n1(a: u8, beats: f32) -> Step {
    // Melodia raddoppiata all'ottava sotto, per un suono più pieno.
    Step { notes: [a, a.saturating_sub(12), 0, 0, 0], beats }
}

const fn ch(n: [u8; MAX_NOTES], beats: f32) -> Step {
    Step { notes: n, beats }
}

const REST: Step = Step { notes: [0; MAX_NOTES], beats: 0.5 };

/// Korobeiniki (tema A di Tetris), un'ottava sotto per stare vicino alla voce.
/// E=64 B=59 C=60 D=62 A=57 F=65 A'=69 G=67
const TETRIS: &[Step] = &[
    n1(64, 1.0),
    n1(59, 0.5),
    n1(60, 0.5),
    n1(62, 1.0),
    n1(60, 0.5),
    n1(59, 0.5),
    n1(57, 1.0),
    n1(57, 0.5),
    n1(60, 0.5),
    n1(64, 1.0),
    n1(62, 0.5),
    n1(60, 0.5),
    n1(59, 1.5),
    n1(60, 0.5),
    n1(62, 1.0),
    n1(64, 1.0),
    n1(60, 1.0),
    n1(57, 1.0),
    n1(57, 2.0),
    REST,
    n1(62, 1.0),
    n1(65, 0.5),
    n1(69, 1.0),
    n1(67, 0.5),
    n1(65, 0.5),
    n1(64, 1.5),
    n1(60, 0.5),
    n1(64, 1.0),
    n1(62, 0.5),
    n1(60, 0.5),
    n1(59, 1.0),
    n1(59, 0.5),
    n1(60, 0.5),
    n1(62, 1.0),
    n1(64, 1.0),
    n1(60, 1.0),
    n1(57, 1.0),
    n1(57, 1.5),
];

/// Coro di accordi minori: Do minore, La bemolle, Fa minore, Sol.
const GANGSTER: &[Step] =
    &[ch([48, 55, 60, 63, 67], 4.0), ch([44, 51, 56, 60, 63], 4.0), ch([41, 48, 53, 56, 60], 4.0), ch([43, 50, 55, 59, 62], 4.0)];

/// Una nota fissa: la classica voce da robot.
const ROBOT: &[Step] = &[ch([45, 57, 0, 0, 0], 4.0)];

#[derive(Clone, Copy, Default)]
struct Osc {
    phase: f32,
    inc: f32,
}

impl Osc {
    /// Dente di sega con correzione polyBLEP (meno "ronzio digitale").
    #[inline]
    fn saw(&mut self) -> f32 {
        let t = self.phase;
        let dt = self.inc;
        let mut y = 2.0 * t - 1.0;
        if dt > 0.0 {
            if t < dt {
                let x = t / dt;
                y -= x + x - x * x - 1.0;
            } else if t > 1.0 - dt {
                let x = (t - 1.0) / dt;
                y -= x * x + x + x + 1.0;
            }
        }
        self.phase += dt;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        y
    }
}

fn midi_to_inc(n: u8) -> f32 {
    440.0 * 2f32.powf((n as f32 - 69.0) / 12.0) / SR
}

struct Synth {
    seq: &'static [Step],
    bpm: f32,
    idx: usize,
    t: f32,
    oscs: [[Osc; 2]; MAX_NOTES],
    active: usize,
}

impl Synth {
    fn new() -> Self {
        let mut s = Self { seq: ROBOT, bpm: 120.0, idx: 0, t: 0.0, oscs: [[Osc::default(); 2]; MAX_NOTES], active: 0 };
        s.load_step();
        s
    }

    fn set(&mut self, seq: &'static [Step], bpm: f32) {
        self.seq = seq;
        self.bpm = bpm;
        self.idx = 0;
        self.t = 0.0;
        self.load_step();
    }

    fn load_step(&mut self) {
        let step = self.seq[self.idx % self.seq.len()];
        self.active = 0;
        for (k, &n) in step.notes.iter().enumerate() {
            if n > 0 {
                let inc = midi_to_inc(n);
                // Due oscillatori leggermente stonati tra loro: suono più largo, da coro.
                self.oscs[k][0].inc = inc * 1.004;
                self.oscs[k][1].inc = inc * 0.996;
                self.active += 1;
            } else {
                self.oscs[k][0].inc = 0.0;
                self.oscs[k][1].inc = 0.0;
            }
        }
    }

    /// `advance`: la melodia va avanti solo mentre parli, così "canti" la canzone.
    #[inline]
    fn next(&mut self, advance: bool) -> f32 {
        if advance {
            self.t += self.bpm / 60.0 / SR;
            let beats = self.seq[self.idx % self.seq.len()].beats;
            if self.t >= beats {
                self.t -= beats;
                self.idx = (self.idx + 1) % self.seq.len();
                self.load_step();
            }
        }
        if self.active == 0 {
            return 0.0;
        }
        let mut y = 0.0;
        for pair in self.oscs.iter_mut() {
            if pair[0].inc > 0.0 {
                y += pair[0].saw() + pair[1].saw();
            }
        }
        y / (self.active as f32 * 2.0).sqrt()
    }
}

struct Vocoder {
    coeffs: [Coeffs; BANDS],
    modulator: [[State; 2]; BANDS],
    carrier: [[State; 2]; BANDS],
    env: [f32; BANDS],
    attack: f32,
    release: f32,
    sib_c: Coeffs,
    sib_s: State,
    voice_env: f32,
    synth: Synth,
}

impl Vocoder {
    fn new() -> Self {
        let (lo, hi) = (120.0f32, 7000.0f32);
        let coeffs = std::array::from_fn(|b| {
            let f = lo * (hi / lo).powf(b as f32 / (BANDS - 1) as f32);
            Coeffs::bandpass(f, 5.0, SR)
        });
        Self {
            coeffs,
            modulator: [[State::default(); 2]; BANDS],
            carrier: [[State::default(); 2]; BANDS],
            env: [0.0; BANDS],
            attack: (-1.0 / (0.004 * SR)).exp(),
            release: (-1.0 / (0.03 * SR)).exp(),
            sib_c: Coeffs::highpass(5000.0, 0.7, SR),
            sib_s: State::default(),
            voice_env: 0.0,
            synth: Synth::new(),
        }
    }

    fn reset(&mut self) {
        for b in 0..BANDS {
            self.modulator[b] = [State::default(); 2];
            self.carrier[b] = [State::default(); 2];
            self.env[b] = 0.0;
        }
        self.sib_s.reset();
        self.voice_env = 0.0;
    }

    #[inline]
    fn process(&mut self, voice: f32) -> f32 {
        let a = voice.abs();
        self.voice_env = if a > self.voice_env { a } else { a + (self.voice_env - a) * 0.9995 };
        let carrier = self.synth.next(self.voice_env > 0.01);
        let mut out = 0.0;
        for b in 0..BANDS {
            let c = &self.coeffs[b];
            // Due passaggi per banda: bande più separate, voce più comprensibile.
            let [m0, m1] = &mut self.modulator[b];
            let m = m1.run(c, m0.run(c, voice));
            let [k0, k1] = &mut self.carrier[b];
            let k = k1.run(c, k0.run(c, carrier));
            let level = m.abs();
            let coeff = if level > self.env[b] { self.attack } else { self.release };
            self.env[b] = level + (self.env[b] - level) * coeff;
            out += k * self.env[b];
        }
        // Le consonanti (s, t, f) non hanno note: le lasciamo passare un po' dalla voce originale.
        let sib = self.sib_s.run(&self.sib_c, voice) * 0.4;
        (out * 9.0).tanh() * 0.8 + sib
    }
}

// ---------------------------------------------------------------------------
// L'effetto completo
// ---------------------------------------------------------------------------

pub struct VoiceFx {
    preset: VoicePreset,
    mix: f32,
    pitch: f32,
    shifter: PitchShifter,
    /// Seconda voce dell'autotune (una quinta sopra).
    harmony: PitchShifter,
    echo: Echo,
    reverb: Reverb,
    vocoder: Vocoder,
    autotune: AutoTune,
    tone: [Coeffs; 2],
    tone_s: [State; 2],
    ring_phase: f32,
    ring_freq: f32,
}

impl VoiceFx {
    pub fn new(preset: VoicePreset, mix: f32, pitch: f32) -> Self {
        let mut v = Self {
            preset,
            mix: 1.0,
            pitch: 0.0,
            shifter: PitchShifter::new(),
            harmony: PitchShifter::new(),
            echo: Echo::new(),
            reverb: Reverb::new(),
            vocoder: Vocoder::new(),
            autotune: AutoTune::new(),
            tone: [Coeffs::IDENTITY; 2],
            tone_s: [State::default(); 2],
            ring_phase: 0.0,
            ring_freq: 0.0,
        };
        v.configure(preset, mix, pitch, true);
        v
    }

    /// Cambia preset e parametri. Se cambia il preset azzera le code (eco, riverbero).
    pub fn set(&mut self, preset: VoicePreset, mix: f32, pitch: f32) {
        let changed = preset != self.preset;
        self.configure(preset, mix, pitch, changed);
    }

    fn configure(&mut self, preset: VoicePreset, mix: f32, pitch: f32, reset: bool) {
        self.preset = preset;
        self.mix = (mix / 100.0).clamp(0.0, 1.0);
        self.pitch = pitch.clamp(-12.0, 12.0);
        if reset {
            self.shifter.reset();
            self.harmony.reset();
            self.echo.reset();
            self.reverb.reset();
            self.vocoder.reset();
            self.autotune.reset();
            self.tone_s = [State::default(); 2];
            self.ring_phase = 0.0;
        }
        use VoicePreset::*;
        let semis = match preset {
            Femminile => 4.5,
            Maschile => -4.5,
            Scoiattolo => 9.0,
            Demone => -9.0,
            Alieno => 5.0,
            Personalizzato => self.pitch,
            _ => 0.0,
        };
        self.shifter.set_semitones(semis);
        self.tone = match preset {
            Femminile => [Coeffs::low_shelf(220.0, -5.0, SR), Coeffs::high_shelf(3000.0, 3.0, SR)],
            Maschile => [Coeffs::low_shelf(180.0, 4.0, SR), Coeffs::high_shelf(4000.0, -3.0, SR)],
            Demone => [Coeffs::low_shelf(150.0, 5.0, SR), Coeffs::IDENTITY],
            Radio => [Coeffs::highpass(450.0, 0.9, SR), Coeffs::lowpass(3000.0, 0.9, SR)],
            _ => [Coeffs::IDENTITY; 2],
        };
        match preset {
            Caverna => self.echo.set(260.0, 0.5),
            Eco => self.echo.set(380.0, 0.45),
            _ => {}
        }
        self.ring_freq = if preset == Alieno { 90.0 } else { 0.0 };
        match preset {
            Robot => self.vocoder.synth.set(ROBOT, 120.0),
            Tetris => self.vocoder.synth.set(TETRIS, 150.0),
            Gangster => self.vocoder.synth.set(GANGSTER, 84.0),
            _ => {}
        }
    }

    /// `true` se il preset usa il cambio di tono (aggiunge circa 25 ms di ritardo).
    pub fn uses_pitch(&self) -> bool {
        !matches!(
            self.preset,
            VoicePreset::Robot | VoicePreset::Radio | VoicePreset::Caverna | VoicePreset::Eco | VoicePreset::Tetris | VoicePreset::Gangster
        )
    }

    #[inline]
    fn wet(&mut self, x: f32) -> f32 {
        use VoicePreset::*;
        let mut y = x;
        if self.preset == Autotune {
            let ratio = self.autotune.feed(y);
            self.shifter.ratio = ratio;
            self.harmony.ratio = ratio * 1.498_307; // una quinta giusta sopra
            let lead = self.shifter.process(y);
            let fifth = self.harmony.process(y);
            let sung = lead + fifth * 0.45;
            return sung + self.reverb.process(sung) * 0.35;
        } else if self.uses_pitch() {
            y = self.shifter.process(y);
        }
        let [s0, s1] = &mut self.tone_s;
        y = s1.run(&self.tone[1], s0.run(&self.tone[0], y));
        match self.preset {
            Robot | Tetris | Gangster => y = self.vocoder.process(y),
            Alieno => {
                self.ring_phase = (self.ring_phase + self.ring_freq / SR).fract();
                y = y * 0.5 + y * (TAU * self.ring_phase).sin() * 0.7;
            }
            Radio => y = (y * 4.0).tanh() * 0.5,
            Demone => y = y + self.reverb.process(y) * 0.6,
            Caverna => {
                let e = self.echo.process(y);
                y = y + e * 0.6 + self.reverb.process(y) * 0.8;
            }
            Eco => y = y + self.echo.process(y) * 0.7,
            _ => {}
        }
        y
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let mix = self.mix;
        for i in 0..l.len() {
            let x = (l[i] + r[i]) * 0.5;
            let y = x * (1.0 - mix) + self.wet(x) * mix;
            l[i] = y;
            r[i] = y;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f32, amp: f32, n: usize) -> Vec<f32> {
        (0..n).map(|i| amp * (TAU * freq * i as f32 / SR).sin()).collect()
    }

    /// Frequenza stimata contando i passaggi per lo zero.
    fn freq_of(x: &[f32]) -> f32 {
        let crossings = x.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        crossings as f32 * SR / x.len() as f32
    }

    fn run(v: &mut VoiceFx, input: &[f32]) -> Vec<f32> {
        let mut l = input.to_vec();
        let mut r = input.to_vec();
        for (a, b) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
            v.process(a, b);
        }
        l
    }

    #[test]
    fn pitch_shift_up_and_down() {
        let x = sine(220.0, 0.3, 48_000);
        let mut up = VoiceFx::new(VoicePreset::Personalizzato, 100.0, 12.0);
        let f = freq_of(&run(&mut up, &x)[9_600..]);
        assert!((f - 440.0).abs() < 25.0, "un'ottava sopra: {f} Hz");
        let mut down = VoiceFx::new(VoicePreset::Personalizzato, 100.0, -12.0);
        let f = freq_of(&run(&mut down, &x)[9_600..]);
        assert!((f - 110.0).abs() < 15.0, "un'ottava sotto: {f} Hz");
    }

    #[test]
    fn vocoder_follows_voice_and_stays_silent_otherwise() {
        let mut v = VoiceFx::new(VoicePreset::Tetris, 100.0, 0.0);
        let silent = run(&mut v, &vec![0.0; 24_000]);
        assert!(silent.iter().all(|s| s.abs() < 1e-3), "senza voce il vocoder tace");
        let voice: Vec<f32> = sine(180.0, 0.3, 48_000).iter().zip(sine(900.0, 0.1, 48_000)).map(|(a, b)| a + b).collect();
        let out = run(&mut v, &voice);
        let peak = out[12_000..].iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak > 0.05 && peak <= 1.2, "con la voce esce suono: picco {peak}");
    }

    fn autotune_ratio_for(freq: f32) -> f32 {
        let mut at = AutoTune::new();
        let mut r = 1.0;
        for s in sine(freq, 0.3, 48_000) {
            r = at.feed(s);
        }
        r
    }

    #[test]
    fn autotune_snaps_to_pentatonic() {
        // 452 Hz è vicino al La (440, nella scala): deve scendere lì.
        let r = autotune_ratio_for(452.0);
        assert!((452.0 * r - 440.0).abs() < 3.0, "intonato a {} Hz", 452.0 * r);
        // 349 Hz è un Fa, fuori scala: va al Mi (329,6) o al Sol (392); il più vicino è il Mi.
        let r = autotune_ratio_for(349.2);
        assert!((349.2 * r - 329.6).abs() < 3.0, "Fa -> Mi: {} Hz", 349.2 * r);
        // Una nota già giusta resta dov'è.
        let r = autotune_ratio_for(220.0);
        assert!((r - 1.0).abs() < 0.01, "La resta La: rapporto {r}");
        assert_eq!(nearest_pentatonic(66.0), 67.0); // Fa# -> Sol
        assert_eq!(nearest_pentatonic(70.4), 69.0); // tra La e Do, più vicino al La
        assert_eq!(nearest_pentatonic(70.6), 72.0); // tra La e Do, più vicino al Do
    }

    #[test]
    fn echo_repeats() {
        let mut v = VoiceFx::new(VoicePreset::Eco, 100.0, 0.0);
        let mut x = vec![0.0; 48_000];
        x[0] = 1.0;
        let out = run(&mut v, &x);
        let d = (0.38 * SR) as usize;
        assert!(out[d].abs() > 0.2, "prima ripetizione a 380 ms: {}", out[d]);
    }

    #[test]
    fn all_presets_are_finite_and_bounded() {
        let mut seed = 7u32;
        let noise: Vec<f32> = (0..48_000)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0) * 0.5
            })
            .collect();
        for p in VoicePreset::ALL {
            let mut v = VoiceFx::new(p, 100.0, 3.0);
            let out = run(&mut v, &noise);
            assert!(out.iter().all(|s| s.is_finite() && s.abs() < 4.0), "{p:?} fuori scala");
        }
    }

    #[test]
    fn mix_zero_is_dry() {
        let x = sine(300.0, 0.3, 4_800);
        let mut v = VoiceFx::new(VoicePreset::Demone, 0.0, 0.0);
        let out = run(&mut v, &x);
        assert!(out.iter().zip(&x).all(|(a, b)| (a - b).abs() < 1e-6));
    }
}
