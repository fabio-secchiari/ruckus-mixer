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
    #[default]
    Normale,
    /// Voce più grave e piena.
    Maschile,
    /// Molto grave.
    Demone,
    /// Cambio di tono libero (manopola Tono).
    Personalizzato,
    /// Autotune "stupido" alla Voicemod: tiene la voce su una nota e salta di nota in nota.
    Autotune,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum VoiceVocoder {
    /// `faccetta_nera` c'era nella 0.3.3 ed è stata tolta: chi l'aveva scelta torna senza vocoder.
    #[default]
    #[serde(alias = "faccetta_nera")]
    Nessuno,
    Robot,
    /// Melodia di Korobeiniki (tema di Tetris), canto popolare di pubblico dominio.
    Tetris,
    /// Melodia del ritornello di "Gangsta's Paradise" (Coolio feat. L.V.), in Sol minore.
    Gangster,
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
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum VoiceColor {
    #[default]
    Nessuno,
    Radio,
    Alieno,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum VoiceSpace {
    #[default]
    Nessuno,
    Eco,
    Caverna,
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
    /// Nota imposta (MIDI): la voce viene portata su questa nota, all'ottava più vicina alla tua.
    /// `None` = nota più vicina della pentatonica (autotune normale).
    target: Option<f32>,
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
            target: None,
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
                        let note = match (self.target, self.note) {
                            // Canzone: la nota della melodia, spostata d'ottava vicino alla voce.
                            (Some(t), _) => t + 12.0 * ((stable - t) / 12.0).round(),
                            (None, Some(n)) if (stable - n).abs() < 1.4 => n,
                            (None, _) => nearest_pentatonic(stable),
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
/// La canzone avanza di un passo per sillaba, quindi il ritmo lo dà chi parla: la durata resta
/// scritta come nello spartito, per chi trascrive o ritocca le melodie.
#[derive(Clone, Copy)]
struct Step {
    notes: [u8; MAX_NOTES],
    #[allow(dead_code)]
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

/// Ritornello di "Gangsta's Paradise" (Coolio feat. L.V.):
/// "Been spending most our lives / Living in a gangsta's paradise".
/// Melodia in Sol minore (G4=67, F4=65, Eb4=63, D4=62, C4=60), con lo stesso
/// schema di Tetris ma su note singole (n1) invece che su accordi (ch).
const GANGSTER: &[Step] = &[
    // "Been spending most our lives"
    n1(67, 0.5), // G4  – Been
    n1(67, 0.5), // G4  – spen-
    n1(67, 0.5), // G4  – -ding
    n1(63, 0.5), // Eb4 – most
    n1(65, 0.5), // F4  – our
    n1(67, 1.5), // G4  – lives (tenuto)
    // "Living in a gangsta's paradise"
    n1(65, 0.5), // F4  – Li-
    n1(63, 0.5), // Eb4 – -vin'
    n1(62, 0.5), // D4  – in
    n1(60, 0.5), // C4  – a
    n1(62, 0.5), // D4  – gang-
    n1(63, 0.5), // Eb4 – -sta's
    n1(65, 0.5), // F4  – pa-
    n1(67, 0.5), // G4  – -ra-
    n1(65, 1.0), // F4  – -dise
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
/// Melodia in Fa maggiore (F4=65, G4=67, A4=69, Bb4=70, C5=72): sale su "bo" e poi scende.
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
    idx: usize,
    oscs: [[Osc; 2]; MAX_NOTES],
    active: usize,
}

impl Synth {
    fn new() -> Self {
        let mut s = Self { seq: ROBOT, idx: 0, oscs: [[Osc::default(); 2]; MAX_NOTES], active: 0 };
        s.load_step();
        s
    }

    fn set(&mut self, seq: &'static [Step]) {
        self.seq = seq;
        self.restart();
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

    /// Passa alla nota successiva (le pause della sequenza si saltano: il ritmo lo dai tu parlando).
    fn advance(&mut self) {
        for _ in 0..self.seq.len() {
            self.idx = (self.idx + 1) % self.seq.len();
            if self.seq[self.idx].notes[0] > 0 {
                break;
            }
        }
        self.load_step();
    }

    /// Torna alla prima nota della canzone.
    fn restart(&mut self) {
        self.idx = 0;
        self.load_step();
    }

    /// Melodia (nota più acuta del passo), in MIDI.
    fn lead(&self) -> Option<f32> {
        let n = self.seq[self.idx % self.seq.len()].notes[0];
        (n > 0).then_some(n as f32)
    }

    /// Più di una nota nella sequenza = una canzone (il robot ne ha una sola).
    fn is_song(&self) -> bool {
        self.seq.len() > 1
    }

    #[inline]
    fn next(&mut self) -> f32 {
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

/// Riconosce l'inizio delle sillabe dall'energia della voce (300 Hz – 3 kHz):
/// ogni sillaba fa avanzare la canzone di una nota. Dopo il picco di una sillaba l'energia
/// deve scendere a meno di un terzo; la sillaba dopo comincia quando risale di tre volte sopra la valle.
struct Syllables {
    band: Coeffs,
    band_s: [State; 2],
    env: f32,
    a_env: f32,
    peak: f32,
    trough: f32,
    armed: bool,
    since: u32,
    silence: u32,
}

/// Sotto questa energia (≈ −50 dBFS) è silenzio.
const SYL_FLOOR: f32 = 1e-5;
const SYL_DROP: f32 = 0.3;
const SYL_RISE: f32 = 3.0;
/// Due sillabe non arrivano a meno di 100 ms l'una dall'altra.
const SYL_MIN_GAP: u32 = (0.1 * SR) as u32;
/// Dopo 600 ms di silenzio la canzone ricomincia da capo.
const SYL_PHRASE_GAP: u32 = (0.6 * SR) as u32;

enum Syllable {
    None,
    /// Nuova sillaba; `true` se arriva dopo una pausa lunga (frase nuova).
    Start(bool),
}

impl Syllables {
    fn new() -> Self {
        Self {
            band: Coeffs::bandpass(950.0, 0.55, SR),
            band_s: [State::default(); 2],
            env: 0.0,
            a_env: (-1.0 / (0.015 * SR)).exp(),
            peak: 0.0,
            trough: SYL_FLOOR,
            armed: true,
            since: SYL_MIN_GAP,
            silence: SYL_PHRASE_GAP,
        }
    }

    fn reset(&mut self) {
        *self = Self::new();
    }

    #[inline]
    fn feed(&mut self, x: f32) -> Syllable {
        let [s0, s1] = &mut self.band_s;
        let b = s1.run(&self.band, s0.run(&self.band, x));
        let e = b * b;
        self.env = e + (self.env - e) * self.a_env;
        self.since = self.since.saturating_add(1);
        if self.env < SYL_FLOOR {
            self.silence = self.silence.saturating_add(1);
            self.armed = true;
            self.trough = SYL_FLOOR;
            return Syllable::None;
        }
        if self.armed {
            self.trough = self.trough.min(self.env);
            if self.env > self.trough * SYL_RISE && self.since >= SYL_MIN_GAP {
                let phrase = self.silence >= SYL_PHRASE_GAP;
                self.armed = false;
                self.since = 0;
                self.silence = 0;
                self.peak = self.env;
                return Syllable::Start(phrase);
            }
        } else {
            self.peak = self.peak.max(self.env);
            if self.env < self.peak * SYL_DROP {
                self.armed = true;
                self.trough = self.env;
            }
        }
        Syllable::None
    }
}

/// Vocoder e "canto": per il robot un sintetizzatore prende la forma della tua voce;
/// per le canzoni la tua voce viene intonata sulla nota della melodia (una nota per sillaba)
/// e il vocoder ci mette sotto il coro.
struct Vocoder {
    coeffs: [Coeffs; BANDS],
    modulator: [[State; 2]; BANDS],
    carrier: [[State; 2]; BANDS],
    env: [f32; BANDS],
    attack: f32,
    release: f32,
    sib_c: Coeffs,
    sib_s: State,
    synth: Synth,
    syllables: Syllables,
    /// Intonazione della voce sulla nota della melodia.
    sing: AutoTune,
    sing_shift: PitchShifter,
    /// Livelli (media dei quadrati) di voce e vocoder, per avere il coro allo stesso volume della voce.
    in_pow: f32,
    voc_pow: f32,
    gain: f32,
    a_pow: f32,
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
            synth: Synth::new(),
            syllables: Syllables::new(),
            sing: AutoTune::new(),
            sing_shift: PitchShifter::new(),
            in_pow: 0.0,
            voc_pow: 0.0,
            gain: 1.0,
            a_pow: (-1.0 / (0.08 * SR)).exp(),
        }
    }

    fn reset(&mut self) {
        for b in 0..BANDS {
            self.modulator[b] = [State::default(); 2];
            self.carrier[b] = [State::default(); 2];
            self.env[b] = 0.0;
        }
        self.sib_s.reset();
        self.syllables.reset();
        self.sing.reset();
        self.sing_shift.reset();
        self.synth.restart();
        self.in_pow = 0.0;
        self.voc_pow = 0.0;
        self.gain = 1.0;
    }

    #[inline]
    fn process(&mut self, voice: f32) -> f32 {
        let song = self.synth.is_song();
        if song {
            match self.syllables.feed(voice) {
                Syllable::Start(true) => self.synth.restart(),
                Syllable::Start(false) => self.synth.advance(),
                Syllable::None => {}
            }
        }
        let carrier = self.synth.next();
        let mut voc = 0.0;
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
            voc += k * self.env[b];
        }
        // Il vocoder esce allo stesso volume della voce che entra (niente saturazione).
        self.in_pow = voice * voice + (self.in_pow - voice * voice) * self.a_pow;
        self.voc_pow = voc * voc + (self.voc_pow - voc * voc) * self.a_pow;
        if self.voc_pow > 1e-12 {
            let target = (self.in_pow / self.voc_pow).sqrt().min(400.0);
            self.gain += (target - self.gain) * 0.0005;
        }
        voc *= self.gain;
        // Le consonanti (s, t, f) non hanno note: passano un po' dalla voce originale.
        let sib = self.sib_s.run(&self.sib_c, voice);
        let y = if song {
            self.sing.target = self.synth.lead();
            self.sing_shift.ratio = self.sing.feed(voice);
            let sung = self.sing_shift.process(voice);
            sung * 0.9 + voc * 0.55 + sib * 0.15
        } else {
            voc + sib * 0.4
        };
        soft_clip(y)
    }
}

/// Lascia passare intatto fino a 0,7 e arrotonda dolcemente sopra, senza mai superare 1.
#[inline]
fn soft_clip(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.7 {
        x
    } else {
        x.signum() * (0.7 + 0.3 * ((a - 0.7) / 0.3).tanh())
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
                VoiceVocoder::Robot => self.vocoder.synth.set(ROBOT),
                VoiceVocoder::Tetris => self.vocoder.synth.set(TETRIS),
                VoiceVocoder::Gangster => self.vocoder.synth.set(GANGSTER),
                VoiceVocoder::CarolOfTheBells => self.vocoder.synth.set(CAROL),
                VoiceVocoder::BlueDaBaDee => self.vocoder.synth.set(BLUE),
                VoiceVocoder::Lacrimosa => self.vocoder.synth.set(LACRIMOSA),
                VoiceVocoder::IMissTheRage => self.vocoder.synth.set(IMISS_THE_RAGE),
                VoiceVocoder::AllStar => self.vocoder.synth.set(ALL_STAR),
                VoiceVocoder::TheNextEpisode => self.vocoder.synth.set(THE_NEXT_EPISODE),
                VoiceVocoder::Macarena => self.vocoder.synth.set(MACARENA),
                VoiceVocoder::Nessuno => {}
            }
        }
    }

    fn vocoder_kind(&self) -> VoiceVocoder {
        let seq = self.vocoder.synth.seq;
        if std::ptr::eq(seq, TETRIS) {
            VoiceVocoder::Tetris
        } else if std::ptr::eq(seq, GANGSTER) {
            VoiceVocoder::Gangster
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

    /// "Sillabe" finte: un tono a 220 Hz acceso 150 ms e quasi spento 90 ms, `n` volte.
    fn syllables(n: usize) -> Vec<f32> {
        let mut x = Vec::new();
        for _ in 0..n {
            x.extend(sine(220.0, 0.3, 7_200));
            x.extend(sine(220.0, 0.01, 4_320));
        }
        x
    }

    #[test]
    fn song_moves_one_note_per_syllable_and_restarts_after_a_pause() {
        let mut v = VoiceFx::new(with(VoiceTone::Normale, VoiceVocoder::AllStar, VoiceColor::Nessuno, VoiceSpace::Nessuno), 100.0, 0.0);
        run(&mut v, &syllables(5));
        assert_eq!(v.vocoder.synth.idx, 4, "cinque sillabe: quinta nota");
        run(&mut v, &vec![0.0; 48_000]);
        run(&mut v, &syllables(2));
        assert_eq!(v.vocoder.synth.idx, 1, "dopo la pausa riparte da capo");
    }

    #[test]
    fn song_sings_the_melody_note() {
        // Voce fissa a 220 Hz (La): sulla prima nota di All Star (Fa) deve uscire un Fa.
        let mut v = VoiceFx::new(with(VoiceTone::Normale, VoiceVocoder::AllStar, VoiceColor::Nessuno, VoiceSpace::Nessuno), 100.0, 0.0);
        run(&mut v, &sine(220.0, 0.3, 24_000));
        // La voce (La, 57) viene portata sul Fa più vicino (53): rapporto 2^(-4/12).
        let r = v.vocoder.sing_shift.ratio;
        assert!((r - 2f32.powf(-4.0 / 12.0)).abs() < 0.01, "rapporto {r}");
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
