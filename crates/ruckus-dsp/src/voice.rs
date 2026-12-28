//! Trasformazione della voce in stile "voice mod": tono, eco, robot, vocoder su melodia.
//!
//! Tutto è allocato alla creazione: cambiare preset o parametri dal thread audio non alloca.
//! Lavora in mono (la voce lo è) e scrive lo stesso segnale sui due canali.

use std::f32::consts::{PI, TAU};

use serde::{Deserialize, Serialize};

use crate::biquad::{Coeffs, State};
use crate::SAMPLE_RATE;

const SR: f32 = SAMPLE_RATE as f32;

/// Gli effetti della voce sono divisi in quattro gruppi che si possono combinare
/// (es. autotune + radio + eco). In ogni gruppo ne è attivo al massimo uno.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum VoiceTone {
    /// Voce più grave e piena.
    Maschile,
    /// Molto grave.
    Demone,
    /// Cambio di tono libero (manopola Tono).
    Personalizzato,
    /// Autotune "stupido" alla Voicemod: tiene la voce su una nota e salta di nota in nota.
    Autotune,
    #[default]
    #[serde(other)]
    Normale,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum VoiceVocoder {
    Robot,
    /// Melodia di Korobeiniki (tema di Tetris), canto popolare di pubblico dominio.
    Tetris,
    /// Giro di accordi di "Gangsta's Paradise" (Ab-Fm-G7-Cm), accordi a 5 note.
    Gangster,
    /// Linea monofonica di 100 passi presa da Gangsta's Paradise: fedele ma più "talkbox".
    GangsterMonoV5Full,
    /// Accordi a 5 note + la nota della melodia: pieno e fedele.
    GangsterFull,
    /// Melodia di "Carol of the Bells" (Shchedryk, Mykola Leontovych, 1914 — pubblico dominio).
    CarolOfTheBells,
    /// Ritornello di "Blue (Da Ba Dee)" (Eiffel 65), in Sol minore.
    BlueDaBaDee,
    /// Incipit *"Lacrimosa dies illa"* dal Requiem K. 626 di Mozart (1791 — pubblico dominio), in Re minore.
    Lacrimosa,
    /// Hook *"I miss the rage"* dalla versione di Mario Judah, in Sol minore.
    IMissTheRage,
    /// Strofa *"Somebody once told me"* di "All Star" (Smash Mouth), in Fa maggiore.
    AllStar,
    /// Riff synth *"da-da-da-da"* di "The Next Episode" (Dr. Dre), in La minore.
    TheNextEpisode,
    /// Ritornello *"Dale a tu cuerpo alegría Macarena"* (Los Del Río), in Do maggiore.
    Macarena,
    /// Un valore sconosciuto (un vocoder tolto, come `faccetta_nera`, o salvato da un'altra
    /// versione) diventa «nessuno» invece di rendere illeggibili tutte le impostazioni.
    #[default]
    #[serde(other)]
    Nessuno,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum VoiceColor {
    Radio,
    Alieno,
    #[default]
    #[serde(other)]
    Nessuno,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum VoiceSpace {
    Eco,
    Caverna,
    #[default]
    #[serde(other)]
    Nessuno,
}

/// Impostazioni della voce.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
pub struct VoiceSettings {
    pub tone: VoiceTone,
    pub vocoder: VoiceVocoder,
    pub color: VoiceColor,
    pub space: VoiceSpace,
}

/// Preset della prima versione (0.3.0 di sviluppo): serve solo a leggere le impostazioni vecchie.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum VoicePreset {
    Femminile,
    Maschile,
    Scoiattolo,
    Demone,
    Robot,
    Alieno,
    Radio,
    Caverna,
    Eco,
    Tetris,
    Gangster,
    Personalizzato,
    Autotune,
}

impl VoicePreset {
    pub fn to_settings(self) -> VoiceSettings {
        let mut v = VoiceSettings::default();
        match self {
            VoicePreset::Maschile => v.tone = VoiceTone::Maschile,
            VoicePreset::Demone => v.tone = VoiceTone::Demone,
            VoicePreset::Personalizzato => v.tone = VoiceTone::Personalizzato,
            VoicePreset::Autotune => v.tone = VoiceTone::Autotune,
            VoicePreset::Robot => v.vocoder = VoiceVocoder::Robot,
            VoicePreset::Tetris => v.vocoder = VoiceVocoder::Tetris,
            VoicePreset::Gangster => v.vocoder = VoiceVocoder::Gangster,
            VoicePreset::Radio => v.color = VoiceColor::Radio,
            VoicePreset::Alieno => v.color = VoiceColor::Alieno,
            VoicePreset::Eco => v.space = VoiceSpace::Eco,
            VoicePreset::Caverna => v.space = VoiceSpace::Caverna,
            // Tolti perché "cringe": diventano voce normale.
            VoicePreset::Femminile | VoicePreset::Scoiattolo => {}
        }
        v
    }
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
    /// Nota su cui la voce è "agganciata" (MIDI), finché non ti sposti abbastanza.
    note: Option<f32>,
    /// Ultime stime (per una mediana: evita salti d'ottava sbagliati).
    history: [f32; 3],
    hist_len: usize,
    /// Stime consecutive senza nota (consonanti, pause).
    unvoiced: u32,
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
            note: None,
            history: [0.0; 3],
            hist_len: 0,
            unvoiced: 0,
        }
    }

    fn reset(&mut self) {
        self.lp_s = [State::default(); 2];
        self.buf.fill(0.0);
        self.target_ratio = 1.0;
        self.ratio = 1.0;
        self.note = None;
        self.hist_len = 0;
        self.unvoiced = 0;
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
        // Primo minimo sotto soglia (YIN). La voce parlata è meno regolare di quella cantata:
        // soglia più larga e, se non basta, il minimo assoluto purché sia abbastanza netto.
        let mut found = None;
        let mut tau = AT_MIN_TAU;
        while tau < AT_MAX_TAU {
            if self.diff[tau] < 0.25 {
                while tau + 1 < AT_MAX_TAU && self.diff[tau + 1] < self.diff[tau] {
                    tau += 1;
                }
                found = Some(tau);
                break;
            }
            tau += 1;
        }
        let tau = match found {
            Some(t) => t,
            None => {
                let (t, v) = (AT_MIN_TAU..AT_MAX_TAU).map(|t| (t, self.diff[t])).fold((0, f32::MAX), |a, b| if b.1 < a.1 { b } else { a });
                if v > 0.45 {
                    return None;
                }
                t
            }
        };
        let (a, b, c) = (self.diff[tau - 1], self.diff[tau], self.diff[tau + 1]);
        let den = a - 2.0 * b + c;
        let shift = if den.abs() > 1e-9 { 0.5 * (a - c) / den } else { 0.0 };
        Some(AT_SR / (tau as f32 + shift))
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
                match self.detect() {
                    Some(f) => {
                        let midi = 69.0 + 12.0 * (f / 440.0).log2();
                        self.history.rotate_left(1);
                        self.history[2] = midi;
                        self.hist_len = (self.hist_len + 1).min(3);
                        let stable = if self.hist_len == 3 {
                            let mut h = self.history;
                            h.sort_by(|a, b| a.total_cmp(b));
                            h[1]
                        } else {
                            midi
                        };
                        // Resta sulla nota attuale finché la voce non se ne allontana di più di un semitono
                        // abbondante: parlando l'intonazione oscilla, così invece la voce "tiene" la nota.
                        let note = match self.note {
                            Some(n) if (stable - n).abs() < 1.4 => n,
                            _ => nearest_pentatonic(stable),
                        };
                        self.note = Some(note);
                        self.unvoiced = 0;
                        self.target_ratio = 2f32.powf((note - midi) / 12.0).clamp(0.5, 2.0);
                    }
                    None => {
                        // Consonanti e pause brevi: tieni la correzione; dopo ~200 ms di silenzio ricomincia.
                        self.unvoiced += 1;
                        if self.unvoiced > 25 {
                            self.note = None;
                            self.hist_len = 0;
                            self.target_ratio = 1.0;
                        }
                    }
                }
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

    /// Riverbero con coda più corta (feedback più basso), per esempio una stanza.
    fn with_feedback(feedback: f32) -> Self {
        Self { feedback, ..Self::new() }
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

const BANDS: usize = 24;
/// Note che possono suonare insieme in un passo. Costa solo oscillatori (le note si sommano
/// prima dei filtri), quindi 16 è comodo anche per gli accordi presi dai file MIDI.
const MAX_NOTES: usize = 16;

/// Un passo della sequenza: note MIDI (0 = nessuna), durata in battiti e volume (velocity, 0–1).
#[derive(Clone, Copy)]
struct Step {
    notes: [u8; MAX_NOTES],
    beats: f32,
    vel: f32,
}

const fn n1(a: u8, beats: f32) -> Step {
    // Melodia raddoppiata all'ottava sotto, per un suono più pieno.
    let mut notes = [0; MAX_NOTES];
    notes[0] = a;
    notes[1] = a.saturating_sub(12);
    Step { notes, beats, vel: 1.0 }
}

/// Accordo: da 1 a MAX_NOTES note (gli 0 restano spenti).
const fn ch<const N: usize>(n: [u8; N], beats: f32) -> Step {
    let mut notes = [0; MAX_NOTES];
    let mut i = 0;
    while i < N {
        notes[i] = n[i];
        i += 1;
    }
    Step { notes, beats, vel: 1.0 }
}

const REST: Step = Step { notes: [0; MAX_NOTES], beats: 0.5, vel: 1.0 };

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

/// Giro armonico di "Gangsta's Paradise" (dal campione di "Pastime Paradise"), in Do minore:
/// Ab → Fm → G7 → Cm, 2 battiti per accordo a 80 BPM. 5 note: basso + triade + ottava.
/// È la versione che all'ascolto è risultata più piena e riconoscibile.
const GANGSTER: &[Step] =
    &[ch([44, 56, 60, 63, 68], 2.0), ch([41, 53, 56, 60, 65], 2.0), ch([43, 55, 59, 62, 65], 2.0), ch([36, 48, 51, 55, 60], 2.0)];

/// Linea monofonica di 100 passi estratta con Basic Pitch da Gangsta's Paradise
/// (`--minimum-note-length 300 --onset-threshold 0.8 --minimum-frequency 350 --maximum-frequency 1500`).
const GANGSTER_MONO_V5_FULL: &[Step] = &[
    n1(72, 2.0),
    n1(72, 0.25),
    n1(60, 0.75),
    n1(72, 1.0),
    n1(71, 0.25),
    n1(59, 1.75),
    n1(72, 0.75),
    n1(67, 0.25),
    n1(55, 1.0),
    n1(72, 0.25),
    n1(60, 0.75),
    n1(72, 1.25),
    n1(60, 0.75),
    n1(72, 1.0),
    n1(71, 0.25),
    n1(59, 2.0),
    n1(72, 0.25),
    n1(60, 0.5),
    n1(67, 0.5),
    n1(55, 0.75),
    n1(72, 0.25),
    n1(60, 3.75),
    n1(71, 0.25),
    n1(59, 0.75),
    n1(71, 2.0),
    n1(67, 0.5),
    n1(55, 0.75),
    n1(72, 0.25),
    n1(60, 1.75),
    n1(72, 2.0),
    n1(71, 0.25),
    n1(59, 0.5),
    n1(71, 1.25),
    n1(72, 0.75),
    n1(67, 0.5),
    n1(55, 0.75),
    n1(72, 0.25),
    n1(60, 1.25),
    n1(60, 2.5),
    n1(71, 0.25),
    n1(59, 1.0),
    n1(71, 0.75),
    n1(72, 0.75),
    n1(67, 0.5),
    n1(67, 0.25),
    n1(55, 0.75),
    n1(72, 0.75),
    n1(72, 1.25),
    n1(72, 2.0),
    n1(71, 0.75),
    n1(71, 2.0),
    n1(67, 0.5),
    n1(67, 0.25),
    n1(55, 0.75),
    n1(72, 0.25),
    n1(60, 0.75),
    n1(72, 1.75),
    n1(72, 1.25),
    n1(71, 1.0),
    n1(71, 0.75),
    n1(72, 0.75),
    n1(67, 0.5),
    n1(67, 0.25),
    n1(55, 0.75),
    n1(72, 0.25),
    n1(60, 3.75),
    n1(71, 0.25),
    n1(59, 2.5),
    n1(67, 0.5),
    n1(55, 0.75),
    n1(72, 0.25),
    n1(60, 1.75),
    n1(72, 2.0),
    n1(71, 0.25),
    n1(59, 1.0),
    n1(71, 1.0),
    n1(72, 0.75),
    n1(67, 0.5),
    n1(55, 0.75),
    n1(72, 0.25),
    n1(60, 0.75),
    n1(72, 1.0),
    n1(72, 1.0),
    n1(72, 1.0),
    n1(71, 0.25),
    n1(59, 1.0),
    n1(71, 1.0),
    n1(72, 0.75),
    n1(67, 0.5),
    n1(55, 0.75),
    n1(72, 0.75),
    n1(60, 0.25),
    n1(72, 1.0),
    n1(72, 0.25),
    n1(60, 1.75),
    n1(71, 2.0),
    n1(72, 0.75),
    n1(67, 0.5),
    n1(55, 0.75),
    n1(72, 0.25),
    REST,
];

/// Accordi del giro (5 note) + la nota della linea monofonica sopra: 61 passi.
/// Il migliore all'ascolto secondo il logbook.
const GANGSTER_FULL: &[Step] = &[
    ch([44, 56, 60, 63, 68, 72], 2.0),
    ch([41, 53, 56, 60, 65, 72], 0.25),
    ch([41, 53, 56, 60, 65, 60], 0.75),
    ch([41, 53, 56, 60, 65, 72], 1.0),
    ch([43, 55, 59, 62, 65, 71], 0.25),
    ch([43, 55, 59, 62, 65, 59], 1.75),
    ch([36, 48, 51, 55, 60, 72], 0.75),
    ch([36, 48, 51, 55, 60, 67], 0.25),
    ch([36, 48, 51, 55, 60, 55], 1.0),
    ch([44, 56, 60, 63, 68, 72], 0.25),
    ch([44, 56, 60, 63, 68, 60], 0.75),
    ch([44, 56, 60, 63, 68, 72], 1.25),
    ch([41, 53, 56, 60, 65, 60], 0.75),
    ch([41, 53, 56, 60, 65, 72], 1.0),
    ch([43, 55, 59, 62, 65, 71], 0.25),
    ch([43, 55, 59, 62, 65, 59], 2.0),
    ch([36, 48, 51, 55, 60, 72], 0.25),
    ch([36, 48, 51, 55, 60, 60], 0.5),
    ch([36, 48, 51, 55, 60, 67], 0.5),
    ch([36, 48, 51, 55, 60, 55], 0.75),
    ch([44, 56, 60, 63, 68, 72], 0.25),
    ch([44, 56, 60, 63, 68, 60], 3.75),
    ch([43, 55, 59, 62, 65, 71], 0.25),
    ch([43, 55, 59, 62, 65, 59], 0.75),
    ch([43, 55, 59, 62, 65, 71], 2.0),
    ch([36, 48, 51, 55, 60, 67], 0.5),
    ch([36, 48, 51, 55, 60, 55], 0.75),
    ch([44, 56, 60, 63, 68, 72], 0.25),
    ch([44, 56, 60, 63, 68, 60], 1.75),
    ch([41, 53, 56, 60, 65, 72], 2.0),
    ch([43, 55, 59, 62, 65, 71], 0.25),
    ch([43, 55, 59, 62, 65, 59], 0.5),
    ch([43, 55, 59, 62, 65, 71], 1.25),
    ch([36, 48, 51, 55, 60, 72], 0.75),
    ch([36, 48, 51, 55, 60, 67], 0.5),
    ch([36, 48, 51, 55, 60, 55], 0.75),
    ch([44, 56, 60, 63, 68, 72], 0.25),
    ch([44, 56, 60, 63, 68, 60], 1.25),
    ch([41, 53, 56, 60, 65, 60], 2.5),
    ch([43, 55, 59, 62, 65, 71], 0.25),
    ch([43, 55, 59, 62, 65, 59], 1.0),
    ch([43, 55, 59, 62, 65, 71], 0.75),
    ch([36, 48, 51, 55, 60, 72], 0.75),
    ch([36, 48, 51, 55, 60, 67], 0.5),
    ch([36, 48, 51, 55, 60, 67], 0.25),
    ch([44, 56, 60, 63, 68, 55], 0.75),
    ch([44, 56, 60, 63, 68, 72], 0.75),
    ch([44, 56, 60, 63, 68, 72], 1.25),
    ch([41, 53, 56, 60, 65, 72], 2.0),
    ch([43, 55, 59, 62, 65, 71], 0.75),
    ch([43, 55, 59, 62, 65, 71], 2.0),
    ch([36, 48, 51, 55, 60, 67], 0.5),
    ch([44, 56, 60, 63, 68, 67], 0.25),
    ch([44, 56, 60, 63, 68, 55], 0.75),
    ch([44, 56, 60, 63, 68, 72], 0.25),
    ch([44, 56, 60, 63, 68, 60], 0.75),
    ch([41, 53, 56, 60, 65, 72], 1.75),
    ch([41, 53, 56, 60, 65, 72], 1.25),
    ch([43, 55, 59, 62, 65, 71], 1.0),
    ch([36, 48, 51, 55, 60, 71], 0.75),
    REST,
];

/// Carol of the Bells (Shchedryk, Mykola Leontovych, 1914 — pubblico dominio).
/// Motivo principale "Hark! how the bells" in La minore: C5-B4-C5-A4 (72-71-72-69),
/// ripetuto 3 volte, poi la variazione "Sweet silver bells" G4-A4-B4-C5 (67-69-71-72).
const CAROL: &[Step] = &[
    // "Hark! how the bells" – C-B-C-A (ostinato, ripetuto 3 volte)
    n1(72, 0.5), // C5  – Hark
    n1(71, 0.5), // B4  – how
    n1(72, 0.5), // C5  – the
    n1(69, 0.5), // A4  – bells
    n1(72, 0.5), // C5
    n1(71, 0.5), // B4
    n1(72, 0.5), // C5
    n1(69, 0.5), // A4
    n1(72, 0.5), // C5
    n1(71, 0.5), // B4
    n1(72, 0.5), // C5
    n1(69, 0.5), // A4
    // "Sweet silver bells" – G-A-B-C (variazione)
    n1(67, 0.5), // G4  – Sweet
    n1(69, 0.5), // A4  – sil-
    n1(71, 0.5), // B4  – -ver
    n1(72, 0.5), // C5  – bells
    REST,
];

/// Ritornello di "Blue (Da Ba Dee)" (Eiffel 65).
/// "I'm blue da ba dee da ba di" in Sol minore (G4=67, F4=65, Eb4=63, D4=62, C4=60, D5=74, C5=72).
/// La discesa cromatica G-F-Eb-D-C è il cuore del ritornello.
const BLUE: &[Step] = &[
    // "I'm blue" – G4 F4 Eb4 (discesa)
    n1(67, 0.5), // G4  – I'm
    n1(65, 0.5), // F4  – blue
    n1(63, 0.5), // Eb4 – (blue)
    // "da ba dee da ba di" – D4 C4 D4 Eb4 F4 G4
    n1(62, 0.5), // D4  – da
    n1(60, 0.5), // C4  – ba
    n1(62, 0.5), // D4  – dee
    n1(63, 0.5), // Eb4 – da
    n1(65, 0.5), // F4  – ba
    n1(67, 0.5), // G4  – di
    // ripetizione "da ba dee da ba di" (più acuta)
    n1(74, 0.5), // D5  – da
    n1(72, 0.5), // C5  – ba
    n1(74, 0.5), // D5  – dee
    n1(72, 0.5), // C5  – da
    n1(67, 0.5), // G4  – ba
    n1(65, 1.0), // F4  – di (tenuto)
    REST,
];

/// Incipit *"Lacrimosa dies illa"* dal Requiem K. 626 di Mozart (1791 — pubblico dominio).
/// Melodia del soprano in Re minore: A4-A4-A4-G4-F4-E4-F4-D4 (69-69-69-67-65-64-65-62).
/// Tre note ribattute sulla dominante (La), discesa e caduta finale sulla tonica (Re).
const LACRIMOSA: &[Step] = &[
    n1(69, 1.0), // A4  – La-
    n1(69, 0.5), // A4  – -cri-
    n1(69, 0.5), // A4  – -mo-
    n1(67, 1.0), // G4  – -sa
    n1(65, 0.5), // F4  – di-
    n1(64, 0.5), // E4  – -es
    n1(65, 1.0), // F4  – il-
    n1(62, 1.5), // D4  – -la (caduta finale, tenuta)
    REST,
];

/// Hook *"I miss the rage"* dalla versione di Mario Judah.
/// Melodia in Sol minore (G4=67, A4=69, Bb4=70, F4=65), zona stretta (3 semitoni)
/// per riprodurre la semplicità ipnotica dell'hook originale.
/// La frase è ripetuta due volte con una discesa finale.
const IMISS_THE_RAGE: &[Step] = &[
    // "I miss the rage" (prima volta)
    n1(67, 0.5), // G4  – I
    n1(67, 0.5), // G4  – miss
    n1(69, 0.5), // A4  – the
    n1(70, 1.0), // Bb4 – rage
    // "I miss the rage" (seconda volta, leggermente variata)
    n1(69, 0.5), // A4  – I
    n1(67, 0.5), // G4  – miss
    n1(65, 0.5), // F4  – the
    n1(67, 1.0), // G4  – rage
    REST,
];

/// Strofa *"Somebody once told me the world is gonna roll me"* di "All Star" (Smash Mouth).
/// Melodia in Fa maggiore (F4=65, G4=67, A4=69, Bb4=70, C5=72), 104 BPM: sale su "bo" e poi scende.
const ALL_STAR: &[Step] = &[
    // "Somebody once told me": salto di quinta su "bo", poi giù fino alla tonica.
    n1(65, 0.5),  // F4  – Some
    n1(72, 0.25), // C5  – bo
    n1(69, 0.25), // A4  – dy
    n1(69, 1.0),  // A4  – once
    n1(67, 0.5),  // G4  – told
    n1(65, 1.0),  // F4  – me
    // "the world is gonna roll me"
    n1(65, 0.5), // F4  – the
    n1(70, 0.5), // Bb4 – world
    n1(69, 0.5), // A4  – is
    n1(69, 0.5), // A4  – gon-
    n1(67, 0.5), // G4  – na
    n1(67, 0.5), // G4  – roll
    n1(65, 1.5), // F4  – me
    REST,
];

/// Riff synth *"da-da-da-da"* di "The Next Episode" (Dr. Dre).
/// Riff in La minore (A4=69, G#4=68), 16 note in 4 battiti a 93 BPM.
/// Il pattern alterna due note ribattute, come il riff originale.
const THE_NEXT_EPISODE: &[Step] = &[
    n1(71, 0.25), // B4
    n1(71, 0.25), // B4
    n1(69, 0.25), // A4
    n1(69, 0.25), // A4
    n1(71, 0.25), // B4
    n1(71, 0.25), // B4
    n1(69, 0.25), // A4
    n1(69, 0.25), // A4
    n1(71, 0.25), // B4
    n1(71, 0.25), // B4
    n1(69, 0.25), // A4
    n1(69, 0.25), // A4
    n1(71, 0.25), // B4
    n1(71, 0.25), // B4
    n1(69, 0.25), // A4
    n1(69, 0.25), // A4
    REST,
];

/// Ritornello *"Dale a tu cuerpo alegría Macarena"* (Los Del Río).
/// Melodia in Do maggiore (G4=67, A4=69, B4=71, E4=64), 103 BPM.
const MACARENA: &[Step] = &[
    // "Dale a tu cuerpo"
    n1(67, 0.5), // G4 – Da
    n1(67, 0.5), // G4 – le
    n1(69, 0.5), // A4 – a
    n1(71, 0.5), // B4 – tu
    n1(67, 0.5), // G4 – cuer
    n1(64, 1.0), // E4 – po
    // "alegría Macarena"
    n1(67, 0.5), // G4 – a
    n1(67, 0.5), // G4 – le
    n1(69, 0.5), // A4 – grí
    n1(71, 0.5), // B4 – a
    n1(67, 0.5), // G4 – Ma
    n1(64, 0.5), // E4 – ca
    n1(67, 0.5), // G4 – re
    n1(64, 1.0), // E4 – na
    REST,
];

/// Una nota fissa: la classica voce da robot.
const ROBOT: &[Step] = &[ch([45, 57], 4.0)];

#[derive(Clone, Copy, Default)]
struct Osc {
    phase: f32,
    inc: f32,
}

/// Correzione polyBLEP: toglie l'aliasing dagli spigoli delle onde (meno "ronzio digitale").
#[inline]
fn blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

impl Osc {
    #[inline]
    fn tick(&mut self) {
        self.phase += self.inc;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
    }

    /// Dente di sega.
    #[inline]
    fn saw(&mut self) -> f32 {
        let (t, dt) = (self.phase, self.inc);
        let y = 2.0 * t - 1.0 - blep(t, dt);
        self.tick();
        y
    }

    /// Onda quadra: dà "corpo" alla nota più bassa.
    #[inline]
    fn square(&mut self) -> f32 {
        let (t, dt) = (self.phase, self.inc);
        let mut y = if t < 0.5 { 1.0 } else { -1.0 };
        y += blep(t, dt);
        y -= blep((t + 0.5).fract(), dt);
        self.tick();
        y
    }
}

fn midi_to_inc(n: u8) -> f32 {
    440.0 * 2f32.powf((n as f32 - 69.0) / 12.0) / SR
}

/// Tre denti di sega per nota, stonati di ±10 cent: suono largo, da ensemble.
const DETUNE: [f32; 3] = [1.0, 1.005_79, 0.994_24];
/// Quanto rumore entra nel carrier: fa passare le consonanti (s, t, f) attraverso le bande alte.
const CARRIER_NOISE: f32 = 0.12;
/// Livello dell'onda quadra sulla nota più bassa.
const BODY: f32 = 0.5;

/// Vibrato leggero (M-2): 5,5 Hz, ±4 cent. Tenerlo basso, sennò le note sembrano stonate.
const VIBRATO_HZ: f32 = 5.5;
const VIBRATO_DEPTH: f32 = 0.002_31; // 4 cent
/// Il vibrato entra solo sulle note tenute: arriva al massimo dopo ~250 ms dall'inizio della nota.
const VIBRATO_DELAY_S: f32 = 0.25;
/// Inviluppo delle note (M-3): attacco 5 ms, rilascio 40 ms.
const NOTE_ATTACK_S: f32 = 0.005;
const NOTE_RELEASE_S: f32 = 0.040;

/// Una voce del sintetizzatore: tre oscillatori, il volume e la frequenza si muovono
/// in modo graduale (niente scatti ai cambi di nota).
#[derive(Clone, Copy, Default)]
struct SynthVoice {
    oscs: [Osc; 3],
    body: Osc,
    /// Frequenza attuale e quella verso cui scivola (in incrementi di fase).
    inc: f32,
    target_inc: f32,
    /// Inviluppo 0–1 (attacco/rilascio) e volume della nota (velocity).
    env: f32,
    on: bool,
    vel: f32,
}

struct Synth {
    seq: &'static [Step],
    bpm: f32,
    idx: usize,
    t: f32,
    voices: [SynthVoice; MAX_NOTES],
    /// Indice della nota più bassa del passo (riceve anche l'onda quadra).
    lowest: usize,
    attack_k: f32,
    release_k: f32,
    /// Glide di frequenza (~8 ms).
    glide_k: f32,
    vib_phase: f32,
    /// Da quanto (in secondi) suona il passo attuale: serve al vibrato ritardato.
    held: f32,
    seed: u32,
}

impl Synth {
    fn new() -> Self {
        let k = |t: f32| (-1.0 / (t * SR)).exp();
        let mut s = Self {
            seq: ROBOT,
            bpm: 120.0,
            idx: 0,
            t: 0.0,
            voices: [SynthVoice::default(); MAX_NOTES],
            lowest: 0,
            attack_k: k(NOTE_ATTACK_S),
            release_k: k(NOTE_RELEASE_S),
            glide_k: k(0.008),
            vib_phase: 0.0,
            held: 0.0,
            seed: 0x1234_5678,
        };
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
        self.held = 0.0;
        let mut lowest = (u8::MAX, 0);
        for (k, &n) in step.notes.iter().enumerate() {
            if n > 0 && self.voices[k].env < 1e-3 {
                // La voce era spenta: parte subito alla nota giusta, senza glide dal nulla,
                // e con fasi a caso (con tutte a zero un accordo grande parte con un picco enorme).
                let phases = [self.rand01(), self.rand01(), self.rand01(), self.rand01()];
                let v = &mut self.voices[k];
                v.inc = midi_to_inc(n);
                for (o, p) in v.oscs.iter_mut().zip(phases) {
                    o.phase = p;
                }
                v.body.phase = phases[3];
            }
            let v = &mut self.voices[k];
            if n > 0 {
                let inc = midi_to_inc(n);
                v.target_inc = inc;
                v.on = true;
                v.vel = step.vel.clamp(0.0, 1.0);
                if n < lowest.0 {
                    lowest = (n, k);
                }
            } else {
                v.on = false;
            }
        }
        self.lowest = lowest.1;
    }

    #[inline]
    fn rand01(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.seed >> 8) as f32 / (1u32 << 24) as f32
    }

    #[inline]
    fn noise(&mut self) -> f32 {
        self.rand01() * 2.0 - 1.0
    }

    /// `advance`: la melodia va avanti solo mentre parli, così "canti" la canzone.
    #[inline]
    fn next(&mut self, advance: bool) -> f32 {
        if advance {
            self.t += self.bpm / 60.0 / SR;
            self.held += 1.0 / SR;
            let beats = self.seq[self.idx % self.seq.len()].beats;
            if self.t >= beats {
                self.t -= beats;
                self.idx = (self.idx + 1) % self.seq.len();
                self.load_step();
            }
        }
        self.vib_phase = (self.vib_phase + VIBRATO_HZ / SR).fract();
        let vib_amount = (self.held / VIBRATO_DELAY_S).min(1.0);
        let vib = 1.0 + VIBRATO_DEPTH * vib_amount * (TAU * self.vib_phase).sin();
        let (ak, rk, ik) = (self.attack_k, self.release_k, self.glide_k);
        let mut y = 0.0;
        let mut power = 0.0;
        for (k, v) in self.voices.iter_mut().enumerate() {
            let (target, coeff) = if v.on { (1.0, ak) } else { (0.0, rk) };
            v.env = target + (v.env - target) * coeff;
            if v.env < 1e-4 {
                continue;
            }
            v.inc = v.target_inc + (v.inc - v.target_inc) * ik;
            let inc = v.inc * vib;
            let mut s = 0.0;
            for (o, d) in v.oscs.iter_mut().zip(DETUNE) {
                o.inc = inc * d;
                s += o.saw();
            }
            // Il volume si normalizza sul numero di note (inviluppo), non sulla velocity:
            // così la velocity resta una vera differenza di volume tra le note.
            let e2 = v.env * v.env;
            power += 3.0 * e2;
            if k == self.lowest {
                v.body.inc = inc;
                s += v.body.square() * BODY;
                power += BODY * BODY * e2;
            }
            y += s * v.env * v.vel;
        }
        if power < 1e-6 {
            return 0.0;
        }
        // Volume costante qualunque sia il numero di note; il rumore segue il volume delle note.
        let level = power.sqrt();
        y / level + self.noise() * CARRIER_NOISE * level.min(1.0)
    }
}

/// Coro leggero: due copie ritardate di poco e modulate lentamente.
struct Chorus {
    buf: Vec<f32>,
    i: usize,
    phase: [f32; 2],
}

const CHORUS_LEN: usize = 2048;

impl Chorus {
    fn new() -> Self {
        Self { buf: vec![0.0; CHORUS_LEN], i: 0, phase: [0.0, 0.37] }
    }

    fn reset(&mut self) {
        self.buf.fill(0.0);
    }

    #[inline]
    fn read(&self, delay: f32) -> f32 {
        let pos = self.i as f32 - delay + CHORUS_LEN as f32;
        let i0 = pos as usize;
        let frac = pos - i0 as f32;
        let a = self.buf[i0 % CHORUS_LEN];
        let b = self.buf[(i0 + 1) % CHORUS_LEN];
        a + (b - a) * frac
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        self.buf[self.i] = x;
        const RATES: [f32; 2] = [0.71, 1.13];
        let mut wet = 0.0;
        for (k, rate) in RATES.into_iter().enumerate() {
            let p = (self.phase[k] + rate / SR).fract();
            self.phase[k] = p;
            // 12 ms ± 3 ms
            let d = (0.012 + 0.003 * (TAU * p).sin()) * SR;
            wet += self.read(d);
        }
        self.i = (self.i + 1) % CHORUS_LEN;
        x * 0.75 + wet * 0.35
    }
}

/// Bande del vocoder: si sovrappongono (Q 3,5 con due passaggi), così tra una e l'altra
/// non restano buchi (circa 2 dB di ondulazione invece di 4,5).
const BAND_LO: f32 = 100.0;
const BAND_HI: f32 = 10_000.0;
const BAND_Q: f32 = 3.5;
/// Volume del vocoder rispetto alla voce che entra.
const VOC_LOUDNESS: f32 = 0.9;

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
    /// Volume medio (quadratico) della voce e del vocoder grezzo, per il guadagno automatico.
    voice_pow: f32,
    out_pow: f32,
    pow_k: f32,
    gain: f32,
    gain_k: f32,
    /// Limitatore: inviluppo dei picchi.
    peak: f32,
    peak_release: f32,
    /// Rifinitura per le canzoni (non per il robot): coro e riverbero corto.
    finish: bool,
    chorus: Chorus,
    room: Reverb,
    synth: Synth,
}

impl Vocoder {
    fn new() -> Self {
        let coeffs = std::array::from_fn(|b| {
            let f = BAND_LO * (BAND_HI / BAND_LO).powf(b as f32 / (BANDS - 1) as f32);
            Coeffs::bandpass(f, BAND_Q, SR)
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
            voice_pow: 0.0,
            out_pow: 0.0,
            pow_k: (-1.0 / (0.05 * SR)).exp(),
            gain: 7.0,
            gain_k: (-1.0 / (0.25 * SR)).exp(),
            peak: 0.0,
            peak_release: (-1.0 / (0.08 * SR)).exp(),
            finish: true,
            chorus: Chorus::new(),
            room: Reverb::with_feedback(0.72),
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
        self.voice_pow = 0.0;
        self.out_pow = 0.0;
        self.gain = 7.0;
        self.peak = 0.0;
        self.chorus.reset();
        self.room.reset();
    }

    #[inline]
    fn process(&mut self, voice: f32) -> f32 {
        let a = voice.abs();
        self.voice_env = if a > self.voice_env { a } else { a + (self.voice_env - a) * 0.9995 };
        let talking = self.voice_env > 0.01;
        let carrier = self.synth.next(talking);
        let mut out = 0.0;
        for b in 0..BANDS {
            let c = &self.coeffs[b];
            let [m0, m1] = &mut self.modulator[b];
            let m = m1.run(c, m0.run(c, voice));
            let [k0, k1] = &mut self.carrier[b];
            let k = k1.run(c, k0.run(c, carrier));
            let level = m.abs();
            let coeff = if level > self.env[b] { self.attack } else { self.release };
            self.env[b] = level + (self.env[b] - level) * coeff;
            out += k * self.env[b];
        }

        // Guadagno automatico: il vocoder esce forte quanto la voce (per VOC_LOUDNESS),
        // senza saturare. Si aggiorna solo mentre parli, così nelle pause non "pompa".
        let pk = self.pow_k;
        self.voice_pow = voice * voice + (self.voice_pow - voice * voice) * pk;
        self.out_pow = out * out + (self.out_pow - out * out) * pk;
        if talking && self.out_pow > 1e-9 {
            let want = (VOC_LOUDNESS * (self.voice_pow / self.out_pow).sqrt()).clamp(0.5, 60.0);
            self.gain = want + (self.gain - want) * self.gain_k;
        }
        let mut y = out * self.gain;

        if self.finish {
            y = self.chorus.process(y);
            y += self.room.process(y) * 0.35;
        }

        // Le consonanti (s, t, f) non hanno note: le lasciamo passare un po' dalla voce originale.
        y += self.sib_s.run(&self.sib_c, voice) * 0.4;

        // Limitatore: abbassa il volume sui picchi invece di distorcere.
        let p = y.abs();
        self.peak = if p > self.peak { p } else { p + (self.peak - p) * self.peak_release };
        if self.peak > 0.8 {
            y *= 0.8 / self.peak;
        }
        soft_clip(y)
    }
}

/// Lineare fino a 0,8, poi curva morbidamente verso 1: sicurezza contro gli ultimi picchi.
#[inline]
fn soft_clip(y: f32) -> f32 {
    let a = y.abs();
    if a <= 0.8 {
        y
    } else {
        y.signum() * (0.8 + 0.2 * ((a - 0.8) / 0.2).tanh())
    }
}

// ---------------------------------------------------------------------------
// L'effetto completo
// ---------------------------------------------------------------------------

pub struct VoiceFx {
    settings: VoiceSettings,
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
    color: [Coeffs; 2],
    color_s: [State; 2],
    ring_phase: f32,
}

impl VoiceFx {
    pub fn new(settings: VoiceSettings, mix: f32, pitch: f32) -> Self {
        let mut v = Self {
            settings,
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
            color: [Coeffs::IDENTITY; 2],
            color_s: [State::default(); 2],
            ring_phase: 0.0,
        };
        v.configure(settings, mix, pitch, true);
        v
    }

    /// Cambia gli effetti e i parametri. Azzera solo le parti che cambiano (niente code che si trascinano).
    pub fn set(&mut self, settings: VoiceSettings, mix: f32, pitch: f32) {
        let old = self.settings;
        self.configure(settings, mix, pitch, false);
        if old.tone != settings.tone {
            self.shifter.reset();
            self.harmony.reset();
            self.autotune.reset();
            self.tone_s = [State::default(); 2];
        }
        if old.vocoder != settings.vocoder {
            self.vocoder.reset();
        }
        if old.color != settings.color {
            self.color_s = [State::default(); 2];
            self.ring_phase = 0.0;
        }
        if old.space != settings.space {
            self.echo.reset();
            self.reverb.reset();
        }
    }

    fn configure(&mut self, settings: VoiceSettings, mix: f32, pitch: f32, reset: bool) {
        self.settings = settings;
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
            self.color_s = [State::default(); 2];
            self.ring_phase = 0.0;
        }
        let semis = match settings.tone {
            VoiceTone::Maschile => -4.5,
            VoiceTone::Demone => -9.0,
            VoiceTone::Personalizzato => self.pitch,
            _ => 0.0,
        };
        self.shifter.set_semitones(semis);
        self.tone = match settings.tone {
            VoiceTone::Maschile => [Coeffs::low_shelf(180.0, 4.0, SR), Coeffs::high_shelf(4000.0, -3.0, SR)],
            VoiceTone::Demone => [Coeffs::low_shelf(150.0, 5.0, SR), Coeffs::IDENTITY],
            _ => [Coeffs::IDENTITY; 2],
        };
        self.color = match settings.color {
            VoiceColor::Radio => [Coeffs::highpass(450.0, 0.9, SR), Coeffs::lowpass(3000.0, 0.9, SR)],
            _ => [Coeffs::IDENTITY; 2],
        };
        match settings.space {
            VoiceSpace::Caverna => self.echo.set(260.0, 0.5),
            VoiceSpace::Eco => self.echo.set(380.0, 0.45),
            VoiceSpace::Nessuno => {}
        }
        if reset || settings.vocoder != self.vocoder_kind() {
            match settings.vocoder {
                VoiceVocoder::Robot => self.vocoder.synth.set(ROBOT, 120.0),
                VoiceVocoder::Tetris => self.vocoder.synth.set(TETRIS, 150.0),
                VoiceVocoder::Gangster => self.vocoder.synth.set(GANGSTER, 80.0),
                VoiceVocoder::GangsterMonoV5Full => self.vocoder.synth.set(GANGSTER_MONO_V5_FULL, 80.0),
                VoiceVocoder::GangsterFull => self.vocoder.synth.set(GANGSTER_FULL, 80.0),
                VoiceVocoder::CarolOfTheBells => self.vocoder.synth.set(CAROL, 130.0),
                VoiceVocoder::BlueDaBaDee => self.vocoder.synth.set(BLUE, 130.0),
                VoiceVocoder::Lacrimosa => self.vocoder.synth.set(LACRIMOSA, 80.0),
                VoiceVocoder::IMissTheRage => self.vocoder.synth.set(IMISS_THE_RAGE, 78.0),
                VoiceVocoder::AllStar => self.vocoder.synth.set(ALL_STAR, 104.0),
                VoiceVocoder::TheNextEpisode => self.vocoder.synth.set(THE_NEXT_EPISODE, 93.0),
                VoiceVocoder::Macarena => self.vocoder.synth.set(MACARENA, 103.0),
                VoiceVocoder::Nessuno => {}
            }
        }
        // Coro e riverbero solo sulle canzoni: il robot resta secco.
        self.vocoder.finish = settings.vocoder != VoiceVocoder::Robot;
    }

    fn vocoder_kind(&self) -> VoiceVocoder {
        let seq = self.vocoder.synth.seq;
        if std::ptr::eq(seq, TETRIS) {
            VoiceVocoder::Tetris
        } else if std::ptr::eq(seq, GANGSTER) {
            VoiceVocoder::Gangster
        } else if std::ptr::eq(seq, GANGSTER_MONO_V5_FULL) {
            VoiceVocoder::GangsterMonoV5Full
        } else if std::ptr::eq(seq, GANGSTER_FULL) {
            VoiceVocoder::GangsterFull
        } else if std::ptr::eq(seq, CAROL) {
            VoiceVocoder::CarolOfTheBells
        } else if std::ptr::eq(seq, BLUE) {
            VoiceVocoder::BlueDaBaDee
        } else if std::ptr::eq(seq, LACRIMOSA) {
            VoiceVocoder::Lacrimosa
        } else if std::ptr::eq(seq, IMISS_THE_RAGE) {
            VoiceVocoder::IMissTheRage
        } else if std::ptr::eq(seq, ALL_STAR) {
            VoiceVocoder::AllStar
        } else if std::ptr::eq(seq, THE_NEXT_EPISODE) {
            VoiceVocoder::TheNextEpisode
        } else if std::ptr::eq(seq, MACARENA) {
            VoiceVocoder::Macarena
        } else {
            VoiceVocoder::Robot
        }
    }

    /// Ordine fisso: tono -> vocoder -> colore -> spazio.
    #[inline]
    fn wet(&mut self, x: f32) -> f32 {
        let s = self.settings;
        let mut y = x;
        match s.tone {
            VoiceTone::Normale => {}
            VoiceTone::Autotune => {
                let ratio = self.autotune.feed(y);
                self.shifter.ratio = ratio;
                self.harmony.ratio = ratio * 1.498_307; // una quinta giusta sopra
                let lead = self.shifter.process(y);
                let fifth = self.harmony.process(y);
                y = lead + fifth * 0.45;
            }
            _ => {
                y = self.shifter.process(y);
                let [s0, s1] = &mut self.tone_s;
                y = s1.run(&self.tone[1], s0.run(&self.tone[0], y));
            }
        }
        if s.vocoder != VoiceVocoder::Nessuno {
            y = self.vocoder.process(y);
        }
        match s.color {
            VoiceColor::Nessuno => {}
            VoiceColor::Radio => {
                let [s0, s1] = &mut self.color_s;
                y = s1.run(&self.color[1], s0.run(&self.color[0], y));
                y = (y * 4.0).tanh() * 0.5;
            }
            VoiceColor::Alieno => {
                self.ring_phase = (self.ring_phase + 90.0 / SR).fract();
                y = y * 0.5 + y * (TAU * self.ring_phase).sin() * 0.7;
            }
        }
        match s.space {
            VoiceSpace::Nessuno => {
                // L'autotune suona meglio con un filo di riverbero anche senza effetto spazio.
                if s.tone == VoiceTone::Autotune {
                    y += self.reverb.process(y) * 0.3;
                }
            }
            VoiceSpace::Eco => y += self.echo.process(y) * 0.7,
            VoiceSpace::Caverna => {
                let e = self.echo.process(y);
                y = y + e * 0.6 + self.reverb.process(y) * 0.8;
            }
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

    fn with(tone: VoiceTone, vocoder: VoiceVocoder, color: VoiceColor, space: VoiceSpace) -> VoiceSettings {
        VoiceSettings { tone, vocoder, color, space }
    }

    fn tone(t: VoiceTone) -> VoiceSettings {
        with(t, VoiceVocoder::Nessuno, VoiceColor::Nessuno, VoiceSpace::Nessuno)
    }

    #[test]
    fn pitch_shift_up_and_down() {
        let x = sine(220.0, 0.3, 48_000);
        let mut up = VoiceFx::new(tone(VoiceTone::Personalizzato), 100.0, 12.0);
        let f = freq_of(&run(&mut up, &x)[9_600..]);
        assert!((f - 440.0).abs() < 25.0, "un'ottava sopra: {f} Hz");
        let mut down = VoiceFx::new(tone(VoiceTone::Personalizzato), 100.0, -12.0);
        let f = freq_of(&run(&mut down, &x)[9_600..]);
        assert!((f - 110.0).abs() < 15.0, "un'ottava sotto: {f} Hz");
    }

    #[test]
    fn vocoder_follows_voice_and_stays_silent_otherwise() {
        for voc in [
            VoiceVocoder::Tetris,
            VoiceVocoder::Gangster,
            VoiceVocoder::GangsterMonoV5Full,
            VoiceVocoder::GangsterFull,
            VoiceVocoder::CarolOfTheBells,
            VoiceVocoder::BlueDaBaDee,
            VoiceVocoder::Lacrimosa,
            VoiceVocoder::IMissTheRage,
            VoiceVocoder::AllStar,
            VoiceVocoder::TheNextEpisode,
            VoiceVocoder::Macarena,
            VoiceVocoder::Robot,
        ] {
            let mut v = VoiceFx::new(with(VoiceTone::Normale, voc, VoiceColor::Nessuno, VoiceSpace::Nessuno), 100.0, 0.0);
            let silent = run(&mut v, &vec![0.0; 24_000]);
            assert!(silent.iter().all(|s| s.abs() < 1e-3), "{voc:?}: senza voce tace");
            let voice: Vec<f32> = sine(180.0, 0.3, 48_000).iter().zip(sine(900.0, 0.1, 48_000)).map(|(a, b)| a + b).collect();
            let out = run(&mut v, &voice);
            let peak = out[12_000..].iter().fold(0.0f32, |m, s| m.max(s.abs()));
            assert!(peak > 0.05 && peak <= 1.2, "{voc:?}: con la voce esce suono, picco {peak}");
        }
    }

    #[test]
    fn vocoder_level_follows_voice_without_clipping() {
        let rms = |x: &[f32]| (x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32).sqrt();
        for amp in [0.05f32, 0.2, 0.6] {
            let mut v = VoiceFx::new(with(VoiceTone::Normale, VoiceVocoder::Gangster, VoiceColor::Nessuno, VoiceSpace::Nessuno), 100.0, 0.0);
            let voice: Vec<f32> = sine(180.0, amp, 96_000).iter().zip(sine(700.0, amp * 0.3, 96_000)).map(|(a, b)| a + b).collect();
            let out = run(&mut v, &voice);
            let tail = &out[48_000..];
            let ratio = rms(tail) / rms(&voice[48_000..]);
            assert!(tail.iter().all(|s| s.abs() <= 1.0), "ampiezza {amp}: oltre 1");
            assert!((0.4..2.0).contains(&ratio), "ampiezza {amp}: volume {ratio} volte la voce");
        }
    }

    const BIG_CHORD: &[Step] = &[ch([36, 40, 43, 48, 52, 55, 60, 64, 67, 72, 76, 79, 84, 88, 91, 96], 4.0)];
    const LOUD: &[Step] = &[Step { vel: 1.0, ..n1(60, 4.0) }];
    const SOFT: &[Step] = &[Step { vel: 0.5, ..n1(60, 4.0) }];

    fn synth_rms(seq: &'static [Step]) -> f32 {
        let mut s = Synth::new();
        s.set(seq, 120.0);
        let x: Vec<f32> = (0..48_000).map(|_| s.next(true)).collect();
        (x[4_800..].iter().map(|v| v * v).sum::<f32>() / 43_200.0).sqrt()
    }

    #[test]
    fn sixteen_notes_stay_bounded() {
        let mut s = Synth::new();
        s.set(BIG_CHORD, 120.0);
        let x: Vec<f32> = (0..48_000).map(|_| s.next(true)).collect();
        let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(x.iter().all(|v| v.is_finite()) && peak < 5.0, "16 note: picco {peak}");
        let r = synth_rms(BIG_CHORD);
        assert!((0.3..1.5).contains(&r), "16 note: rms {r}");
    }

    #[test]
    fn velocity_changes_volume() {
        let ratio = synth_rms(SOFT) / synth_rms(LOUD);
        assert!((0.4..0.65).contains(&ratio), "velocity 0,5 -> volume {ratio}");
    }

    #[test]
    fn echo_repeats() {
        let mut v = VoiceFx::new(with(VoiceTone::Normale, VoiceVocoder::Nessuno, VoiceColor::Nessuno, VoiceSpace::Eco), 100.0, 0.0);
        let mut x = vec![0.0; 48_000];
        x[0] = 1.0;
        let out = run(&mut v, &x);
        let d = (0.38 * SR) as usize;
        assert!(out[d].abs() > 0.2, "prima ripetizione a 380 ms: {}", out[d]);
    }

    fn noise(n: usize) -> Vec<f32> {
        let mut seed = 7u32;
        (0..n)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0) * 0.5
            })
            .collect()
    }

    #[test]
    fn every_combination_is_finite_and_bounded() {
        let x = noise(24_000);
        let tones = [VoiceTone::Normale, VoiceTone::Maschile, VoiceTone::Demone, VoiceTone::Personalizzato, VoiceTone::Autotune];
        let vocs = [
            VoiceVocoder::Nessuno,
            VoiceVocoder::Robot,
            VoiceVocoder::Tetris,
            VoiceVocoder::Gangster,
            VoiceVocoder::GangsterMonoV5Full,
            VoiceVocoder::GangsterFull,
            VoiceVocoder::CarolOfTheBells,
            VoiceVocoder::BlueDaBaDee,
            VoiceVocoder::Lacrimosa,
            VoiceVocoder::IMissTheRage,
            VoiceVocoder::AllStar,
            VoiceVocoder::TheNextEpisode,
            VoiceVocoder::Macarena,
        ];
        let colors = [VoiceColor::Nessuno, VoiceColor::Radio, VoiceColor::Alieno];
        let spaces = [VoiceSpace::Nessuno, VoiceSpace::Eco, VoiceSpace::Caverna];
        for t in tones {
            for v in vocs {
                for c in colors {
                    for s in spaces {
                        let mut fx = VoiceFx::new(with(t, v, c, s), 100.0, 3.0);
                        let out = run(&mut fx, &x);
                        assert!(out.iter().all(|y| y.is_finite() && y.abs() < 6.0), "{t:?} {v:?} {c:?} {s:?} fuori scala");
                    }
                }
            }
        }
    }

    #[test]
    fn switching_settings_does_not_blow_up() {
        let x = noise(4_800);
        let mut fx = VoiceFx::new(tone(VoiceTone::Autotune), 100.0, 0.0);
        run(&mut fx, &x);
        fx.set(with(VoiceTone::Autotune, VoiceVocoder::Nessuno, VoiceColor::Radio, VoiceSpace::Eco), 100.0, 0.0);
        let out = run(&mut fx, &x);
        assert!(out.iter().all(|y| y.is_finite()));
    }

    #[test]
    fn mix_zero_is_dry() {
        let x = sine(300.0, 0.3, 4_800);
        let mut v = VoiceFx::new(with(VoiceTone::Demone, VoiceVocoder::Nessuno, VoiceColor::Nessuno, VoiceSpace::Caverna), 0.0, 0.0);
        let out = run(&mut v, &x);
        assert!(out.iter().zip(&x).all(|(a, b)| (a - b).abs() < 1e-6));
    }

    fn autotune_ratio_for(samples: &[f32]) -> f32 {
        let mut at = AutoTune::new();
        let mut r = 1.0;
        for &s in samples {
            r = at.feed(s);
        }
        r
    }

    #[test]
    fn autotune_snaps_to_pentatonic() {
        let r = autotune_ratio_for(&sine(452.0, 0.3, 48_000));
        assert!((452.0 * r - 440.0).abs() < 3.0, "La: {} Hz", 452.0 * r);
        let r = autotune_ratio_for(&sine(349.2, 0.3, 48_000));
        assert!((349.2 * r - 329.6).abs() < 3.0, "Fa -> Mi: {} Hz", 349.2 * r);
        assert_eq!(nearest_pentatonic(66.0), 67.0);
        assert_eq!(nearest_pentatonic(70.4), 69.0);
        assert_eq!(nearest_pentatonic(70.6), 72.0);
    }

    /// Parlando l'intonazione scivola: l'autotune deve tenere la nota invece di seguirla.
    #[test]
    fn autotune_holds_note_while_speech_drifts() {
        // Voce che scivola da 210 a 232 Hz (circa 1,7 semitoni) in un secondo.
        let n = 48_000;
        let mut phase = 0.0f32;
        let glide: Vec<f32> = (0..n)
            .map(|i| {
                let f = 210.0 + 22.0 * i as f32 / n as f32;
                phase = (phase + f / SR).fract();
                0.3 * (TAU * phase).sin()
            })
            .collect();
        let mut at = AutoTune::new();
        let mut outs = Vec::new();
        for (i, &s) in glide.iter().enumerate() {
            let r = at.feed(s);
            if i > 4_800 && i % 2_400 == 0 {
                let f_in = 210.0 + 22.0 * i as f32 / n as f32;
                outs.push(f_in * r);
            }
        }
        // L'uscita resta su La (220 Hz): una sola nota tenuta.
        assert!(outs.iter().all(|f| (f - 220.0).abs() < 4.0), "uscita {outs:?}");
    }

    /// Le pause brevi (consonanti) non fanno perdere la nota.
    #[test]
    fn autotune_keeps_correction_through_short_gaps() {
        let mut x = sine(452.0, 0.3, 24_000);
        x.extend(std::iter::repeat_n(0.0, 2_400)); // 50 ms di silenzio
        let r = autotune_ratio_for(&x);
        assert!((452.0 * r - 440.0).abs() < 3.0, "dopo la pausa: {} Hz", 452.0 * r);
    }
}
