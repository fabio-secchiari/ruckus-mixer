//! Il cuore del mixer: prende i blocchi dai canali, applica effetti e volumi, somma sulle uscite.
//!
//! Gira dentro il callback del dispositivo "orologio" (di solito il mic virtuale).
//! Niente allocazioni e niente lock qui dentro: i comandi arrivano da una coda lock-free.

use std::sync::atomic::{AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::Arc;

use ruckus_dsp::resample::{DriftResampler, FrameSource};
use ruckus_dsp::util::time_coeff;
use ruckus_dsp::{Chain, FxSlot, Sidechain, SAMPLE_RATE};

use crate::config::Routes;
use crate::soundboard::{Voice, MAX_VOICES};

/// Massimo di frame elaborati in un colpo; i callback più lunghi vengono spezzati.
pub(crate) const MAX_BLOCK: usize = 1024;

pub(crate) type Frame = [f32; 2];

pub(crate) struct RingSource(pub rtrb::Consumer<Frame>);

impl FrameSource for RingSource {
    fn available(&self) -> usize {
        self.0.slots()
    }
    fn pop(&mut self) -> Option<Frame> {
        self.0.pop().ok()
    }
}

// ---------------------------------------------------------------------------
// Meter condivisi con la UI
// ---------------------------------------------------------------------------

/// Picchi e stato, scritti dal thread audio e letti (e azzerati) dalla UI.
pub struct Meters {
    pub(crate) strips: Vec<[AtomicU32; 2]>,
    pub(crate) buses: [[AtomicU32; 2]; 2],
    /// 0 = niente gate, 1 = chiuso, 2 = aperto
    pub(crate) gates: Vec<AtomicU8>,
    pub(crate) voices: [(AtomicU64, AtomicU32); MAX_VOICES],
    pub(crate) load: AtomicU32,
}

impl Meters {
    pub(crate) fn new(strips: usize) -> Self {
        Self {
            strips: (0..strips).map(|_| [AtomicU32::new(0), AtomicU32::new(0)]).collect(),
            buses: Default::default(),
            gates: (0..strips).map(|_| AtomicU8::new(0)).collect(),
            voices: std::array::from_fn(|_| (AtomicU64::new(0), AtomicU32::new(0))),
            load: AtomicU32::new(0),
        }
    }

    fn put_peak(slot: &[AtomicU32; 2], l: &[f32], r: &[f32]) {
        let pl = l.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let pr = r.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        // Per float non negativi l'ordine dei bit coincide con l'ordine dei valori.
        slot[0].fetch_max(pl.to_bits(), Ordering::Relaxed);
        slot[1].fetch_max(pr.to_bits(), Ordering::Relaxed);
    }

    pub(crate) fn take(slot: &[AtomicU32; 2]) -> [f32; 2] {
        [f32::from_bits(slot[0].swap(0, Ordering::Relaxed)), f32::from_bits(slot[1].swap(0, Ordering::Relaxed))]
    }
}

// ---------------------------------------------------------------------------
// Comandi dalla UI
// ---------------------------------------------------------------------------

pub(crate) enum Command {
    StripGain(usize, f32),
    StripMute(usize, bool),
    StripRoutes(usize, Routes),
    /// Livello lineare di un canale verso un'uscita (indice dell'uscita).
    StripSend(usize, usize, f32),
    StripFx(usize, usize, FxSlot),
    BusGain(usize, f32),
    BusMute(usize, bool),
    BusFx(usize, usize, FxSlot),
    /// Suona una voce. Con `toggle` un suono già in riproduzione viene fermato invece di ripartire.
    Play {
        voice: Voice,
        toggle: bool,
    },
    Stop(u64),
    StopAll,
}

// ---------------------------------------------------------------------------
// Canali
// ---------------------------------------------------------------------------

struct Smoothed {
    cur: f32,
    target: f32,
}

impl Smoothed {
    fn new(v: f32) -> Self {
        Self { cur: v, target: v }
    }
    /// Applica il guadagno con una rampa lineare lungo il blocco (niente "zip" quando muovi il fader).
    fn apply(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        if n == 0 {
            return;
        }
        if (self.cur - self.target).abs() < 1e-6 {
            let g = self.cur;
            if g != 1.0 {
                l.iter_mut().for_each(|x| *x *= g);
                r.iter_mut().for_each(|x| *x *= g);
            }
            return;
        }
        let step = (self.target - self.cur) / n as f32;
        for i in 0..n {
            self.cur += step;
            l[i] *= self.cur;
            r[i] *= self.cur;
        }
        self.cur = self.target;
    }
}

pub(crate) enum StripInput {
    /// Dispositivo o app: i campioni arrivano da un altro thread tramite ring buffer.
    External {
        src: RingSource,
        rs: DriftResampler,
    },
    Soundboard,
    /// Sorgente non disponibile (dispositivo scollegato, app chiusa): silenzio.
    Silent,
}

pub(crate) struct StripRt {
    pub input: StripInput,
    pub chain: Chain,
    gain: Smoothed,
    muted: Smoothed,
    pub routes: Routes,
    sends: [Smoothed; 2],
    pub voice: bool,
    l: Vec<f32>,
    r: Vec<f32>,
}

impl StripRt {
    pub fn new(input: StripInput, chain: Chain, gain: f32, mute: bool, routes: Routes, voice: bool) -> Self {
        Self {
            input,
            chain,
            gain: Smoothed::new(gain),
            muted: Smoothed::new(if mute { 0.0 } else { 1.0 }),
            routes,
            sends: [Smoothed::new(1.0), Smoothed::new(1.0)],
            voice,
            l: vec![0.0; MAX_BLOCK],
            r: vec![0.0; MAX_BLOCK],
        }
    }

    /// Livelli lineari verso cuffie e mic virtuale.
    pub fn with_sends(mut self, monitor: f32, virtual_mic: f32) -> Self {
        self.sends = [Smoothed::new(monitor), Smoothed::new(virtual_mic)];
        self
    }
}

pub(crate) struct BusRt {
    pub chain: Chain,
    gain: Smoothed,
    muted: Smoothed,
    l: Vec<f32>,
    r: Vec<f32>,
}

impl BusRt {
    pub fn new(chain: Chain, gain: f32, mute: bool) -> Self {
        Self {
            chain,
            gain: Smoothed::new(gain),
            muted: Smoothed::new(if mute { 0.0 } else { 1.0 }),
            l: vec![0.0; MAX_BLOCK],
            r: vec![0.0; MAX_BLOCK],
        }
    }
}

pub(crate) struct MixCore {
    strips: Vec<StripRt>,
    buses: [BusRt; 2],
    voices: Vec<Voice>,
    voice_env: f32,
    voice_release: f32,
    cmds: rtrb::Consumer<Command>,
    meters: Arc<Meters>,
}

impl MixCore {
    pub fn new(strips: Vec<StripRt>, buses: [BusRt; 2], cmds: rtrb::Consumer<Command>, meters: Arc<Meters>) -> Self {
        Self {
            strips,
            buses,
            voices: Vec::with_capacity(MAX_VOICES),
            voice_env: 0.0,
            // L'inviluppo della voce si aggiorna una volta per blocco: costante riferita a blocchi da ~256 frame.
            voice_release: time_coeff(200.0, SAMPLE_RATE as f32 / 256.0),
            cmds,
            meters,
        }
    }

    fn apply_commands(&mut self) {
        while let Ok(cmd) = self.cmds.pop() {
            match cmd {
                Command::StripGain(i, g) => {
                    if let Some(s) = self.strips.get_mut(i) {
                        s.gain.target = g;
                    }
                }
                Command::StripMute(i, m) => {
                    if let Some(s) = self.strips.get_mut(i) {
                        s.muted.target = if m { 0.0 } else { 1.0 };
                    }
                }
                Command::StripSend(i, bus, g) => {
                    if let Some(sm) = self.strips.get_mut(i).and_then(|s| s.sends.get_mut(bus)) {
                        sm.target = g;
                    }
                }
                Command::StripRoutes(i, r) => {
                    if let Some(s) = self.strips.get_mut(i) {
                        s.routes = r;
                    }
                }
                Command::StripFx(i, slot, fx) => {
                    if let Some(s) = self.strips.get_mut(i) {
                        s.chain.update_slot(slot, fx);
                    }
                }
                Command::BusGain(i, g) => {
                    if let Some(b) = self.buses.get_mut(i) {
                        b.gain.target = g;
                    }
                }
                Command::BusMute(i, m) => {
                    if let Some(b) = self.buses.get_mut(i) {
                        b.muted.target = if m { 0.0 } else { 1.0 };
                    }
                }
                Command::BusFx(i, slot, fx) => {
                    if let Some(b) = self.buses.get_mut(i) {
                        b.chain.update_slot(slot, fx);
                    }
                }
                Command::Play { voice, toggle } => {
                    // Ripremere un loop, o qualsiasi suono con `toggle`, lo ferma.
                    // Altrimenti ogni pressione aggiunge una copia che si sovrappone alle altre (spam).
                    let stops = toggle || voice.mode == crate::soundboard::PlayMode::Loop;
                    let mut found = false;
                    if stops {
                        for v in self.voices.iter_mut().filter(|v| v.key == voice.key && v.fade.is_none()) {
                            found = true;
                            v.stop();
                        }
                    }
                    if !found {
                        if self.voices.len() == MAX_VOICES {
                            // Pieno: lascia spazio togliendo la voce più vecchia.
                            self.voices.remove(0);
                        }
                        self.voices.push(voice);
                    }
                }
                Command::Stop(key) => self.voices.iter_mut().filter(|v| v.key == key).for_each(Voice::stop),
                Command::StopAll => self.voices.iter_mut().for_each(Voice::stop),
            }
        }
    }

    /// Elabora `n` frame (al massimo [`MAX_BLOCK`]). Dopo, le uscite si leggono con [`MixCore::bus`].
    pub fn render(&mut self, n: usize) {
        debug_assert!(n <= MAX_BLOCK);
        self.apply_commands();

        // 1. Riempie i buffer dei canali.
        for s in self.strips.iter_mut() {
            let (l, r) = (&mut s.l[..n], &mut s.r[..n]);
            match &mut s.input {
                StripInput::External { src, rs } => rs.process(src, l, r),
                StripInput::Soundboard => {
                    l.fill(0.0);
                    r.fill(0.0);
                    self.voices.retain_mut(|v| v.render(l, r, 1.0));
                }
                StripInput::Silent => {
                    l.fill(0.0);
                    r.fill(0.0);
                }
            }
        }

        // 2. Effetti: prima i canali voce, così il loro livello può comandare il ducking degli altri.
        let mut voice_peak = 0.0f32;
        for pass_voice in [true, false] {
            let sc = Sidechain { voice_level: self.voice_env };
            for (i, s) in self.strips.iter_mut().enumerate() {
                if s.voice != pass_voice {
                    continue;
                }
                let (l, r) = (&mut s.l[..n], &mut s.r[..n]);
                s.chain.process(l, r, &sc);
                s.gain.apply(l, r);
                s.muted.apply(l, r);
                Meters::put_peak(&self.meters.strips[i], l, r);
                self.meters.gates[i].store(
                    match s.chain.gate_open() {
                        None => 0,
                        Some(false) => 1,
                        Some(true) => 2,
                    },
                    Ordering::Relaxed,
                );
                if s.voice {
                    voice_peak = voice_peak.max(l.iter().chain(r.iter()).fold(0.0f32, |m, v| m.max(v.abs())));
                }
            }
            if pass_voice {
                self.voice_env = if voice_peak > self.voice_env { voice_peak } else { self.voice_env * self.voice_release };
            }
        }

        // 3. Somma sulle uscite.
        for (bi, b) in self.buses.iter_mut().enumerate() {
            b.l[..n].fill(0.0);
            b.r[..n].fill(0.0);
            for s in self.strips.iter_mut() {
                let routed = if bi == 0 { s.routes.monitor } else { s.routes.virtual_mic };
                let send = &mut s.sends[bi];
                if !routed {
                    send.cur = send.target;
                    continue;
                }
                // Rampa lineare lungo il blocco: muovere il livello non fa click.
                let (g0, g1) = (send.cur, send.target);
                let step = (g1 - g0) / n as f32;
                for k in 0..n {
                    let g = g0 + step * (k + 1) as f32;
                    b.l[k] += s.l[k] * g;
                    b.r[k] += s.r[k] * g;
                }
                send.cur = g1;
            }
            let (l, r) = (&mut b.l[..n], &mut b.r[..n]);
            b.chain.process(l, r, &Sidechain { voice_level: self.voice_env });
            b.gain.apply(l, r);
            b.muted.apply(l, r);
            Meters::put_peak(&self.meters.buses[bi], l, r);
        }

        // 4. Stato dei suoni per la UI.
        for (i, slot) in self.meters.voices.iter().enumerate() {
            match self.voices.get(i) {
                Some(v) if v.fade.is_none() => {
                    slot.0.store(v.key, Ordering::Relaxed);
                    slot.1.store(v.progress().to_bits(), Ordering::Relaxed);
                }
                _ => slot.0.store(0, Ordering::Relaxed),
            }
        }
    }

    pub fn bus(&self, i: usize, n: usize) -> (&[f32], &[f32]) {
        (&self.buses[i].l[..n], &self.buses[i].r[..n])
    }

    #[cfg(test)]
    pub fn meters(&self) -> &Meters {
        &self.meters
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::soundboard::{PlayMode, SoundData};
    use ruckus_dsp::{FxParams, FxSlot};

    fn core_with(strips: Vec<StripRt>) -> (MixCore, rtrb::Producer<Command>) {
        let (tx, rx) = rtrb::RingBuffer::new(64);
        let meters = Arc::new(Meters::new(strips.len()));
        let buses = [
            BusRt::new(Chain::new(&[]), 1.0, false),
            BusRt::new(Chain::new(&[FxSlot::new(true, FxParams::Limiter { ceiling_db: -1.0 })]), 1.0, false),
        ];
        (MixCore::new(strips, buses, rx, meters), tx)
    }

    #[test]
    fn routes_soundboard_to_both_buses_and_mic_only_to_virtual() {
        let (mut ptx, prx) = rtrb::RingBuffer::<Frame>::new(48_000);
        for _ in 0..600 {
            ptx.push([0.25, 0.25]).unwrap();
        }
        let mic = StripRt::new(
            StripInput::External { src: RingSource(prx), rs: DriftResampler::new(48_000, 48_000, 480) },
            Chain::new(&[]),
            1.0,
            false,
            Routes { monitor: false, virtual_mic: true },
            true,
        );
        let sb = StripRt::new(StripInput::Soundboard, Chain::new(&[]), 1.0, false, Routes { monitor: true, virtual_mic: true }, false);
        let (mut core, mut tx) = core_with(vec![mic, sb]);

        let data = Arc::new(SoundData { l: vec![0.1; 48_000], r: vec![0.1; 48_000], lufs: None });
        tx.push(Command::Play { voice: Voice::new(7, data, 1.0, PlayMode::Once), toggle: false }).unwrap();
        for _ in 0..8 {
            for _ in 0..512 {
                ptx.push([0.25, 0.25]).unwrap();
            }
            core.render(512);
        }
        let (ml, _) = core.bus(0, 512);
        let (vl, _) = core.bus(1, 512);
        assert!((ml[100] - 0.1).abs() < 1e-3, "cuffie: solo soundboard, {}", ml[100]);
        assert!((vl[100] - 0.35).abs() < 1e-2, "mic virtuale: mic + soundboard, {}", vl[100]);
        assert_eq!(core.meters().voices[0].0.load(Ordering::Relaxed), 7);

        tx.push(Command::StripMute(0, true)).unwrap();
        tx.push(Command::StopAll).unwrap();
        for _ in 0..4 {
            core.render(512);
        }
        let (vl, _) = core.bus(1, 512);
        assert!(vl.iter().all(|v| v.abs() < 1e-6));
    }

    #[test]
    fn send_level_per_bus() {
        let sb = StripRt::new(StripInput::Soundboard, Chain::new(&[]), 1.0, false, Routes { monitor: true, virtual_mic: true }, false)
            .with_sends(1.0, 1.0);
        let (mut core, mut tx) = core_with(vec![sb]);
        let data = Arc::new(SoundData { l: vec![0.2; 48_000], r: vec![0.2; 48_000], lufs: None });
        tx.push(Command::StripSend(0, 0, 0.5)).unwrap();
        tx.push(Command::Play { voice: Voice::new(9, data, 1.0, PlayMode::Once), toggle: false }).unwrap();
        core.render(512);
        core.render(512);
        let (m, _) = core.bus(0, 512);
        let (v, _) = core.bus(1, 512);
        assert!((m[100] - 0.1).abs() < 1e-3, "cuffie a metà: {}", m[100]);
        assert!((v[100] - 0.2).abs() < 1e-3, "mic virtuale intero: {}", v[100]);
    }

    #[test]
    fn spam_overlaps_copies() {
        let sb = StripRt::new(StripInput::Soundboard, Chain::new(&[]), 1.0, false, Routes { monitor: true, virtual_mic: false }, false);
        let (mut core, mut tx) = core_with(vec![sb]);
        let data = Arc::new(SoundData { l: vec![0.1; 48_000], r: vec![0.1; 48_000], lufs: None });
        for _ in 0..3 {
            tx.push(Command::Play { voice: Voice::new(5, data.clone(), 1.0, PlayMode::Once), toggle: false }).unwrap();
        }
        core.render(512);
        let (l, _) = core.bus(0, 512);
        assert!((l[100] - 0.3).abs() < 1e-3, "tre copie sovrapposte: {}", l[100]);
    }

    #[test]
    fn loop_toggles_off_when_pressed_again() {
        let sb = StripRt::new(StripInput::Soundboard, Chain::new(&[]), 1.0, false, Routes { monitor: true, virtual_mic: false }, false);
        let (mut core, mut tx) = core_with(vec![sb]);
        let data = Arc::new(SoundData { l: vec![0.1; 1000], r: vec![0.1; 1000], lufs: None });
        tx.push(Command::Play { voice: Voice::new(3, data.clone(), 1.0, PlayMode::Loop), toggle: false }).unwrap();
        core.render(512);
        tx.push(Command::Play { voice: Voice::new(3, data, 1.0, PlayMode::Loop), toggle: false }).unwrap();
        for _ in 0..3 {
            core.render(512);
        }
        let (l, _) = core.bus(0, 512);
        assert!(l.iter().all(|v| v.abs() < 1e-6), "il loop si ferma alla seconda pressione");
    }
}
