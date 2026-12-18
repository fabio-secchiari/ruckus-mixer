//! L'oggetto [`Engine`]: avvia i dispositivi, smista i comandi e ricostruisce tutto quando serve.
//!
//! Gli stream di cpal vivono in un thread dedicato ("host audio") perché su alcune piattaforme
//! non si possono spostare tra thread. Il resto del programma parla con l'engine con metodi normali.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, StreamTrait};
use parking_lot::Mutex;
use ruckus_dsp::resample::DriftResampler;
use ruckus_dsp::util::{db_to_lin, lin_to_db};
use ruckus_dsp::{Chain, FxSlot, SAMPLE_RATE};
use serde::Serialize;

use crate::appcapture::AppCapture;
use crate::config::{BusId, EngineConfig, InputSource, Routes};
use crate::devices::{device_name, find_input, find_output, find_virtual_mic, same_device};
use crate::mixcore::{BusRt, Command, Frame, Meters, MixCore, RingSource, StripInput, StripRt, MAX_BLOCK};
use crate::soundboard::{PlayMode, SoundData, Voice};

// ---------------------------------------------------------------------------
// Dati per la UI
// ---------------------------------------------------------------------------

#[derive(Serialize, Clone, Debug, Default)]
pub struct StripMeter {
    pub id: String,
    /// Picco in dBFS per canale sinistro e destro dall'ultima lettura.
    pub peak_db: [f32; 2],
    /// Stato del gate se presente e acceso.
    pub gate_open: Option<bool>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct MeterSnapshot {
    pub strips: Vec<StripMeter>,
    pub monitor_db: [f32; 2],
    pub virtual_mic_db: [f32; 2],
    /// Chiavi ([`crate::sound_key`]) e avanzamento 0..1 dei suoni in riproduzione.
    pub playing: Vec<(u64, f32)>,
    /// Frazione del tempo disponibile usata dal mixer (0..1).
    pub load: f32,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct EngineStatus {
    pub running: bool,
    /// Dispositivo che fa da orologio per tutto il mix.
    pub clock_device: Option<String>,
    pub monitor_device: Option<String>,
    pub virtual_mic_device: Option<String>,
    /// Latenza stimata dal microfono al mic virtuale, in millisecondi.
    pub latency_ms: f32,
    /// Il mic virtuale è in modalità esclusiva: non finisce nella condivisione dello schermo.
    pub virtual_exclusive: bool,
    /// Problemi da mostrare all'utente (dispositivo mancante, VB-CABLE non installato…).
    pub problems: Vec<String>,
}

// ---------------------------------------------------------------------------
// Engine
// ---------------------------------------------------------------------------

struct Shared {
    cmd: Mutex<Option<rtrb::Producer<Command>>>,
    meters: Mutex<Option<Arc<Meters>>>,
    status: Mutex<EngineStatus>,
    config: Mutex<EngineConfig>,
    needs_rebuild: AtomicBool,
}

enum HostMsg {
    Rebuild,
    Shutdown,
}

pub struct Engine {
    shared: Arc<Shared>,
    host_tx: mpsc::Sender<HostMsg>,
    host: Option<std::thread::JoinHandle<()>>,
}

impl Engine {
    /// Avvia il motore con la configurazione data. Gli errori di dispositivo non bloccano: finiscono in [`EngineStatus::problems`].
    pub fn start(config: EngineConfig) -> Engine {
        let shared = Arc::new(Shared {
            cmd: Mutex::new(None),
            meters: Mutex::new(None),
            status: Mutex::new(EngineStatus::default()),
            config: Mutex::new(config),
            needs_rebuild: AtomicBool::new(false),
        });
        let (tx, rx) = mpsc::channel();
        let sh = shared.clone();
        let host = std::thread::Builder::new().name("ruckus host audio".into()).spawn(move || host_thread(sh, rx)).expect("thread host audio");
        let _ = tx.send(HostMsg::Rebuild);
        Engine { shared, host_tx: tx, host: Some(host) }
    }

    pub fn config(&self) -> EngineConfig {
        self.shared.config.lock().clone()
    }

    pub fn status(&self) -> EngineStatus {
        self.shared.status.lock().clone()
    }

    /// Sostituisce tutta la configurazione e riavvia i dispositivi (cambio microfono, nuovo canale…).
    pub fn reconfigure(&self, config: EngineConfig) {
        *self.shared.config.lock() = config;
        let _ = self.host_tx.send(HostMsg::Rebuild);
    }

    /// Riavvia i dispositivi con la configurazione attuale.
    pub fn restart(&self) {
        let _ = self.host_tx.send(HostMsg::Rebuild);
    }

    fn send(&self, c: Command) {
        if let Some(p) = self.shared.cmd.lock().as_mut() {
            let _ = p.push(c);
        }
    }

    fn strip_index(&self, id: &str) -> Option<usize> {
        self.shared.config.lock().inputs.iter().position(|s| s.id == id)
    }

    pub fn set_strip_gain(&self, id: &str, gain_db: f32) {
        let gain_db = gain_db.clamp(-60.0, 12.0);
        let Some(i) = self.strip_index(id) else { return };
        self.shared.config.lock().inputs[i].gain_db = gain_db;
        self.send(Command::StripGain(i, db_to_lin(gain_db)));
    }

    pub fn set_strip_mute(&self, id: &str, mute: bool) {
        let Some(i) = self.strip_index(id) else { return };
        self.shared.config.lock().inputs[i].mute = mute;
        self.send(Command::StripMute(i, mute));
    }

    pub fn set_strip_routes(&self, id: &str, routes: Routes) {
        let Some(i) = self.strip_index(id) else { return };
        self.shared.config.lock().inputs[i].routes = routes;
        self.send(Command::StripRoutes(i, routes));
    }

    /// Livello di un canale verso un'uscita, da −60 a +6 dB.
    pub fn set_strip_send(&self, id: &str, bus: BusId, db: f32) {
        let db = db.clamp(-60.0, 6.0);
        let Some(i) = self.strip_index(id) else { return };
        {
            let mut cfg = self.shared.config.lock();
            let s = &mut cfg.inputs[i].sends;
            match bus {
                BusId::Monitor => s.monitor_db = db,
                BusId::VirtualMic => s.virtual_mic_db = db,
            }
        }
        self.send(Command::StripSend(i, bus.index(), db_to_lin(db)));
    }

    pub fn set_strip_fx(&self, id: &str, slot: usize, fx: FxSlot) -> bool {
        let Some(i) = self.strip_index(id) else { return false };
        {
            let mut cfg = self.shared.config.lock();
            let Some(cur) = cfg.inputs[i].chain.get_mut(slot) else { return false };
            if cur.params.kind() != fx.params.kind() {
                return false;
            }
            *cur = fx;
        }
        self.send(Command::StripFx(i, slot, fx));
        true
    }

    pub fn set_bus_gain(&self, bus: BusId, gain_db: f32) {
        let gain_db = gain_db.clamp(-60.0, 12.0);
        self.shared.config.lock().bus_mut(bus).gain_db = gain_db;
        self.send(Command::BusGain(bus.index(), db_to_lin(gain_db)));
    }

    pub fn set_bus_mute(&self, bus: BusId, mute: bool) {
        self.shared.config.lock().bus_mut(bus).mute = mute;
        self.send(Command::BusMute(bus.index(), mute));
    }

    pub fn set_bus_fx(&self, bus: BusId, slot: usize, fx: FxSlot) -> bool {
        {
            let mut cfg = self.shared.config.lock();
            let Some(cur) = cfg.bus_mut(bus).chain.get_mut(slot) else { return false };
            if cur.params.kind() != fx.params.kind() {
                return false;
            }
            *cur = fx;
        }
        self.send(Command::BusFx(bus.index(), slot, fx));
        true
    }

    /// Suona un suono della soundboard. `volume_db` è il volume del singolo suono.
    /// La normalizzazione (se accesa sul canale soundboard) è applicata qui.
    pub fn play(&self, key: u64, data: Arc<SoundData>, volume_db: f32, mode: PlayMode, toggle: bool) {
        let norm = {
            let cfg = self.shared.config.lock();
            cfg.inputs.iter().find(|s| s.source == InputSource::Soundboard).and_then(|s| {
                s.chain.iter().find_map(|fx| match fx.params {
                    ruckus_dsp::FxParams::Normalize { target_lufs } if fx.on => Some(target_lufs),
                    _ => None,
                })
            })
        };
        let norm_db = match (norm, data.lufs) {
            (Some(target), Some(lufs)) => (target - lufs).clamp(-24.0, 12.0),
            _ => 0.0,
        };
        let gain = db_to_lin(volume_db + norm_db);
        self.send(Command::Play { voice: Voice::new(key, data, gain, mode), toggle });
    }

    pub fn stop_sound(&self, key: u64) {
        self.send(Command::Stop(key));
    }

    pub fn stop_all(&self) {
        self.send(Command::StopAll);
    }

    /// Legge e azzera i picchi accumulati dall'ultima chiamata.
    pub fn meters(&self) -> MeterSnapshot {
        let Some(m) = self.shared.meters.lock().clone() else {
            return MeterSnapshot { monitor_db: [-100.0; 2], virtual_mic_db: [-100.0; 2], ..Default::default() };
        };
        let ids: Vec<String> = self.shared.config.lock().inputs.iter().map(|s| s.id.clone()).collect();
        let to_db = |p: [f32; 2]| [lin_to_db(p[0]), lin_to_db(p[1])];
        MeterSnapshot {
            strips: ids
                .into_iter()
                .enumerate()
                .filter(|(i, _)| *i < m.strips.len())
                .map(|(i, id)| StripMeter {
                    id,
                    peak_db: to_db(Meters::take(&m.strips[i])),
                    gate_open: match m.gates[i].load(Ordering::Relaxed) {
                        1 => Some(false),
                        2 => Some(true),
                        _ => None,
                    },
                })
                .collect(),
            monitor_db: to_db(Meters::take(&m.buses[0])),
            virtual_mic_db: to_db(Meters::take(&m.buses[1])),
            playing: m
                .voices
                .iter()
                .filter_map(|(k, p)| {
                    let k = k.load(Ordering::Relaxed);
                    (k != 0).then(|| (k, f32::from_bits(p.load(Ordering::Relaxed))))
                })
                .collect(),
            load: f32::from_bits(m.load.load(Ordering::Relaxed)),
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.host_tx.send(HostMsg::Shutdown);
        if let Some(h) = self.host.take() {
            let _ = h.join();
        }
    }
}

// ---------------------------------------------------------------------------
// Thread host: costruisce e tiene in vita gli stream
// ---------------------------------------------------------------------------

#[derive(Default)]
struct Running {
    streams: Vec<cpal::Stream>,
    #[cfg(windows)]
    outputs: Vec<crate::winout::WinOutput>,
    captures: Vec<AppCapture>,
}

fn host_thread(shared: Arc<Shared>, rx: mpsc::Receiver<HostMsg>) {
    let mut running = Running::default();
    loop {
        let msg = rx.recv_timeout(Duration::from_millis(500));
        let rebuild = match msg {
            Ok(HostMsg::Shutdown) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Ok(HostMsg::Rebuild) => true,
            Err(mpsc::RecvTimeoutError::Timeout) => shared.needs_rebuild.swap(false, Ordering::Relaxed),
        };
        if rebuild {
            // Più richieste ravvicinate (es. trascini un menu) valgono come una sola.
            while let Ok(m) = rx.try_recv() {
                if matches!(m, HostMsg::Shutdown) {
                    return;
                }
            }
            drop(std::mem::take(&mut running)); // ferma tutto prima di riaprire i dispositivi
            *shared.cmd.lock() = None;
            let cfg = shared.config.lock().clone();
            let (mut r, mut status) = build(&cfg, &shared, false);
            // Se il mic virtuale non si apre, teniamo almeno le cuffie: si sente e si vedono i meter.
            if !status.running && status.virtual_mic_device.is_some() {
                let first = std::mem::take(&mut status.problems);
                drop(r);
                (r, status) = build(&cfg, &shared, true);
                let mut problems: Vec<String> = first.into_iter().filter(|p| !p.starts_with("Cuffie")).collect();
                problems.extend(status.problems.into_iter().filter(|p| !p.contains("VB-CABLE non trovato")));
                status.problems = problems;
            }
            running = r;
            log::info!("motore audio: {:?}", status);
            *shared.status.lock() = status;
        }
    }
    drop(running);
}

fn frames_for_ms(ms: u32, rate: u32) -> usize {
    (rate as usize * ms as usize / 1000).max(64)
}

/// Converte un callback d'ingresso (qualsiasi numero di canali) in frame stereo nel ring buffer.
fn push_interleaved(data: &[f32], channels: usize, tx: &mut rtrb::Producer<Frame>) {
    for f in data.chunks_exact(channels.max(1)) {
        let frame = match channels {
            1 => [f[0], f[0]],
            _ => [f[0], f[1]],
        };
        if tx.push(frame).is_err() {
            break;
        }
    }
}

fn open_input_stream(device: &cpal::Device, loopback: bool, tx: rtrb::Producer<Frame>, shared: &Arc<Shared>) -> Result<(cpal::Stream, u32), String> {
    let cfg = if loopback { device.default_output_config() } else { device.default_input_config() }.map_err(|e| e.to_string())?;
    let rate = cfg.sample_rate();
    let channels = cfg.channels() as usize;
    let stream_cfg = cpal::StreamConfig { channels: cfg.channels(), sample_rate: rate, buffer_size: buffer_size(rate) };
    let sh = shared.clone();
    let err = move |e: cpal::Error| on_stream_error(&sh, e);
    let stream = match cfg.sample_format() {
        cpal::SampleFormat::F32 => {
            let mut tx = tx;
            device.build_input_stream(stream_cfg, move |d: &[f32], _: &cpal::InputCallbackInfo| push_interleaved(d, channels, &mut tx), err, None)
        }
        cpal::SampleFormat::I16 => {
            let mut tx = tx;
            let mut tmp = Vec::with_capacity(8192);
            device.build_input_stream(
                stream_cfg,
                move |d: &[i16], _: &cpal::InputCallbackInfo| {
                    tmp.clear();
                    tmp.extend(d.iter().map(|&s| s as f32 / 32768.0));
                    push_interleaved(&tmp, channels, &mut tx)
                },
                err,
                None,
            )
        }
        cpal::SampleFormat::I32 => {
            let mut tx = tx;
            let mut tmp = Vec::with_capacity(8192);
            device.build_input_stream(
                stream_cfg,
                move |d: &[i32], _: &cpal::InputCallbackInfo| {
                    tmp.clear();
                    tmp.extend(d.iter().map(|&s| s as f32 / 2_147_483_648.0));
                    push_interleaved(&tmp, channels, &mut tx)
                },
                err,
                None,
            )
        }
        other => return Err(format!("formato {other} non supportato")),
    }
    .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok((stream, rate))
}

/// Dimensione dei buffer dei dispositivi. Su Linux (PulseAudio/PipeWire) va chiesta esplicitamente:
/// il default è di circa 2 secondi e il mix andrebbe a scatti. Altrove decide il sistema.
fn buffer_size(rate: u32) -> cpal::BufferSize {
    if cfg!(target_os = "linux") {
        cpal::BufferSize::Fixed(rate / 100) // 10 ms
    } else {
        cpal::BufferSize::Default
    }
}

fn on_stream_error(shared: &Shared, e: cpal::Error) {
    match e.kind() {
        cpal::ErrorKind::Xrun => {}
        cpal::ErrorKind::DeviceChanged | cpal::ErrorKind::StreamInvalidated | cpal::ErrorKind::DeviceNotAvailable => {
            log::warn!("dispositivo cambiato o scollegato ({e}), riavvio il motore");
            shared.needs_rebuild.store(true, Ordering::Relaxed);
        }
        _ => log::warn!("errore stream audio: {e}"),
    }
}

fn build(cfg: &EngineConfig, shared: &Arc<Shared>, skip_virtual: bool) -> (Running, EngineStatus) {
    let mut run = Running::default();
    let mut status = EngineStatus::default();
    let meters = Arc::new(Meters::new(cfg.inputs.len()));
    let mut input_latency_frames = 0usize;

    // --- Ingressi ---------------------------------------------------------
    let mut strips = Vec::with_capacity(cfg.inputs.len());
    for s in &cfg.inputs {
        let external = |rate_hint: u32| -> (rtrb::Producer<Frame>, rtrb::Consumer<Frame>, usize) {
            let (tx, rx) = rtrb::RingBuffer::new(rate_hint as usize); // un secondo di margine
            (tx, rx, frames_for_ms(cfg.latency_ms, rate_hint))
        };
        let input = match &s.source {
            InputSource::Soundboard => StripInput::Soundboard,
            InputSource::Device { device } | InputSource::Loopback { device } => {
                let is_loopback = matches!(s.source, InputSource::Loopback { .. });
                // Su Windows il loopback si apre sul dispositivo di uscita (WASAPI);
                // su Linux si registra dalla sorgente "monitor" di quell'uscita.
                let loopback = is_loopback && cfg!(windows);
                #[cfg(target_os = "linux")]
                let dev = if is_loopback {
                    crate::linux::monitor_of(device.as_deref()).and_then(|m| find_input(Some(&m)))
                } else {
                    find_input(device.as_deref())
                };
                #[cfg(not(target_os = "linux"))]
                let dev = if loopback { find_output(device.as_deref()) } else { find_input(device.as_deref()) };
                match dev {
                    None => {
                        status.problems.push(format!("{}: dispositivo non trovato", s.name));
                        StripInput::Silent
                    }
                    Some(dev) => {
                        let rate = (if loopback { dev.default_output_config() } else { dev.default_input_config() })
                            .map(|c| c.sample_rate())
                            .unwrap_or(SAMPLE_RATE);
                        let (tx, rx, target) = external(rate);
                        match open_input_stream(&dev, loopback, tx, shared) {
                            Ok((stream, rate)) => {
                                run.streams.push(stream);
                                if s.voice {
                                    input_latency_frames = input_latency_frames.max(target * SAMPLE_RATE as usize / rate as usize);
                                }
                                StripInput::External { src: RingSource(rx), rs: DriftResampler::new(rate, SAMPLE_RATE, target) }
                            }
                            Err(e) => {
                                status.problems.push(format!("{}: impossibile aprire «{}» ({e})", s.name, device_name(&dev)));
                                StripInput::Silent
                            }
                        }
                    }
                }
            }
            InputSource::App { exe } => match exe {
                None => StripInput::Silent,
                Some(exe) => {
                    let (tx, rx, target) = external(SAMPLE_RATE);
                    run.captures.push(AppCapture::start(exe.clone(), tx));
                    StripInput::External { src: RingSource(rx), rs: DriftResampler::new(SAMPLE_RATE, SAMPLE_RATE, target) }
                }
            },
        };
        strips.push(
            StripRt::new(input, Chain::new(&s.chain), db_to_lin(s.gain_db), s.mute, s.routes, s.voice)
                .with_sends(db_to_lin(s.sends.monitor_db), db_to_lin(s.sends.virtual_mic_db)),
        );
    }
    let buses = BusId::ALL.map(|b| {
        let c = cfg.bus(b);
        BusRt::new(Chain::new(&c.chain), db_to_lin(c.gain_db), c.mute)
    });

    // --- Uscite -----------------------------------------------------------
    {
        let list = crate::devices::list_devices();
        let names = |v: &[crate::DeviceInfo]| v.iter().map(|d| d.name.as_str()).collect::<Vec<_>>().join(" | ");
        log::info!("dispositivi di riproduzione: {}", names(&list.outputs));
        log::info!("dispositivi di registrazione: {}", names(&list.inputs));
    }
    #[cfg(target_os = "linux")]
    if !skip_virtual && cfg.virtual_mic.device.is_none() {
        if let Err(e) = crate::linux::ensure_virtual_mic() {
            status.problems.push(format!("Impossibile creare il microfono virtuale: {e}"));
        }
    }
    let virt = if skip_virtual { None } else { find_virtual_mic(cfg.virtual_mic.device.as_deref()) };
    let mut mon = find_output(cfg.monitor.device.as_deref());
    if virt.is_none() {
        status.problems.push(if cfg.virtual_mic.device.is_some() {
            "Mic virtuale: il dispositivo scelto non c'è più".into()
        } else {
            if cfg!(windows) {
                "VB-CABLE non trovato: installalo per mandare l'audio a Discord e ai giochi".into()
            } else {
                "Microfono virtuale non trovato: serve PulseAudio o PipeWire con pulseaudio-utils".into()
            }
        });
    }
    if let (Some(v), Some(m)) = (&virt, &mon) {
        if same_device(v, m) {
            status.problems.push("Cuffie e mic virtuale puntano allo stesso dispositivo: scegli le cuffie nelle impostazioni".into());
            mon = None;
        }
    }
    status.virtual_mic_device = virt.as_ref().map(device_name);
    status.monitor_device = mon.as_ref().map(device_name);

    // L'orologio è il mic virtuale (è l'uscita che non deve mai scattare); senza VB-CABLE le cuffie.
    let (clock, clock_bus, secondary) = match (virt, mon) {
        (Some(v), m) => (v, BusId::VirtualMic, m.map(|m| (m, BusId::Monitor))),
        (None, Some(m)) => (m, BusId::Monitor, None),
        (None, None) => {
            status.problems.push("Nessun dispositivo di uscita disponibile".into());
            return (run, status);
        }
    };

    let (cmd_tx, cmd_rx) = rtrb::RingBuffer::new(1024);
    let mut core = MixCore::new(strips, buses, cmd_rx, meters.clone());

    // Seconda uscita: riceve il suo mix tramite ring buffer e un resampler che segue la deriva dei clock.
    let mut sec_tx: Option<rtrb::Producer<Frame>> = None;
    if let Some((dev, _bus)) = &secondary {
        let (tx, rx) = rtrb::RingBuffer::<Frame>::new(SAMPLE_RATE as usize);
        let latency_ms = cfg.latency_ms;
        let opened = open_output(dev, shared, false, move |rate| {
            let mut src = RingSource(rx);
            let mut rs = DriftResampler::new(SAMPLE_RATE, rate, frames_for_ms(latency_ms, SAMPLE_RATE));
            let (mut l, mut r) = (vec![0.0f32; MAX_BLOCK], vec![0.0f32; MAX_BLOCK]);
            move |out: &mut [f32], ch: usize| {
                for chunk in out.chunks_mut(MAX_BLOCK * ch) {
                    let n = chunk.len() / ch;
                    rs.process(&mut src, &mut l[..n], &mut r[..n]);
                    write_frames(chunk, ch, &l[..n], &r[..n]);
                }
            }
        });
        match opened {
            Ok((s, _, _)) => {
                s.keep(&mut run);
                sec_tx = Some(tx);
            }
            Err(e) => status.problems.push(format!("Cuffie: impossibile aprire «{}» ({e})", device_name(dev))),
        }
    }

    let clock_i = clock_bus.index();
    let other_i = 1 - clock_i;
    let meters_cb = meters.clone();
    let exclusive = cfg.exclusive_virtual_mic && clock_bus == BusId::VirtualMic;
    let main = open_output(&clock, shared, exclusive, move |rate| {
        // Se il dispositivo non lavora a 48 kHz il mix viene prodotto a blocchi in una coda
        // e convertito alla sua frequenza; altrimenti va dritto nel buffer del dispositivo.
        let mut pull = (rate != SAMPLE_RATE).then(|| {
            let (tx, rx) = rtrb::RingBuffer::<Frame>::new(SAMPLE_RATE as usize / 4);
            (tx, RingSource(rx), DriftResampler::fixed(SAMPLE_RATE, rate))
        });
        let ratio = SAMPLE_RATE as f64 / rate as f64;
        let (mut lb, mut rb) = (vec![0.0f32; MAX_BLOCK], vec![0.0f32; MAX_BLOCK]);
        move |out: &mut [f32], ch: usize| {
            let t0 = Instant::now();
            let total = out.len() / ch;
            let mut feed_secondary = |core: &MixCore, n: usize| {
                if let Some(tx) = sec_tx.as_mut() {
                    let (l2, r2) = core.bus(other_i, n);
                    for k in 0..n {
                        if tx.push([l2[k], r2[k]]).is_err() {
                            break;
                        }
                    }
                }
            };
            for chunk in out.chunks_mut(MAX_BLOCK * ch) {
                let n = chunk.len() / ch;
                match pull.as_mut() {
                    None => {
                        core.render(n);
                        let (l, r) = core.bus(clock_i, n);
                        write_frames(chunk, ch, l, r);
                        feed_secondary(&core, n);
                    }
                    Some((tx, src, rs)) => {
                        let need = (n as f64 * ratio).ceil() as usize + 8;
                        while src.0.slots() < need {
                            const STEP: usize = 256;
                            core.render(STEP);
                            let (l, r) = core.bus(clock_i, STEP);
                            for k in 0..STEP {
                                let _ = tx.push([l[k], r[k]]);
                            }
                            feed_secondary(&core, STEP);
                        }
                        rs.process(src, &mut lb[..n], &mut rb[..n]);
                        write_frames(chunk, ch, &lb[..n], &rb[..n]);
                    }
                }
            }
            let budget = total as f32 / rate as f32;
            let used = t0.elapsed().as_secs_f32();
            let prev = f32::from_bits(meters_cb.load.load(Ordering::Relaxed));
            meters_cb.load.store((prev * 0.95 + (used / budget.max(1e-6)) * 0.05).to_bits(), Ordering::Relaxed);
        }
    });
    match main {
        Ok((s, _, excl)) => {
            s.keep(&mut run);
            status.virtual_exclusive = excl;
        }
        Err(e) => {
            let label = if clock_bus == BusId::VirtualMic { "Mic virtuale" } else { "Cuffie" };
            status.problems.push(format!("{label}: impossibile aprire «{}» ({e})", device_name(&clock)));
            return (run, status);
        }
    }

    // Stima della latenza: buffer d'ingresso + coda + denoise (10 ms) + periodo d'uscita (~10 ms).
    status.latency_ms = (input_latency_frames as f32 / SAMPLE_RATE as f32) * 1000.0 + 10.0 + 10.0;
    status.clock_device = Some(device_name(&clock));
    status.running = true;
    *shared.meters.lock() = Some(meters);
    *shared.cmd.lock() = Some(cmd_tx);
    (run, status)
}

fn write_frames(out: &mut [f32], ch: usize, l: &[f32], r: &[f32]) {
    for (k, frame) in out.chunks_exact_mut(ch).enumerate() {
        match ch {
            1 => frame[0] = (l[k] + r[k]) * 0.5,
            _ => {
                frame[0] = l[k];
                frame[1] = r[k];
                // Canali in più (5.1, 7.1): li lasciamo muti, il mix è stereo.
                frame[2..].fill(0.0);
            }
        }
    }
}

enum OutStream {
    Cpal(cpal::Stream),
    #[cfg(windows)]
    Win(crate::winout::WinOutput),
}

impl OutStream {
    fn keep(self, run: &mut Running) {
        match self {
            OutStream::Cpal(s) => run.streams.push(s),
            #[cfg(windows)]
            OutStream::Win(w) => run.outputs.push(w),
        }
    }
}

/// Apre un'uscita stereo a 48 kHz. Su Windows usa WASAPI diretto (vedi `winout`), con ripiego su cpal.
/// `make` riceve la frequenza del dispositivo e restituisce il callback, che lavora sempre in f32.
/// Con `exclusive` (solo Windows) prova prima la modalità esclusiva, poi quella normale.
/// Restituisce anche se la modalità esclusiva è riuscita.
fn open_output<M, F>(device: &cpal::Device, shared: &Arc<Shared>, exclusive: bool, make: M) -> Result<(OutStream, u32, bool), String>
where
    M: FnOnce(u32) -> F,
    F: FnMut(&mut [f32], usize) + Send + 'static,
{
    let rate = SAMPLE_RATE;
    // Il callback viene creato una volta sola e condiviso tra i tentativi (solo uno stream lo userà).
    let f = Arc::new(Mutex::new(make(rate)));
    let mut errors: Vec<String> = Vec::new();
    #[cfg(not(windows))]
    let _ = exclusive;

    #[cfg(windows)]
    {
        let id = device.id().map(|i| i.id().to_string()).unwrap_or_default();
        let sh = shared.clone();
        let on_error: Arc<dyn Fn() + Send + Sync> = Arc::new(move || sh.needs_rebuild.store(true, Ordering::Relaxed));
        if exclusive {
            match crate::winout::open(id.clone(), device_name(device), f.clone(), on_error.clone(), rate, true) {
                Ok(w) => {
                    log::info!("uscita «{}»: {} Hz stereo (WASAPI esclusivo)", device_name(device), rate);
                    return Ok((OutStream::Win(w), rate, true));
                }
                Err(e) => log::warn!("uscita «{}»: modalità esclusiva rifiutata ({e}), uso quella normale", device_name(device)),
            }
        }
        match crate::winout::open(id, device_name(device), f.clone(), on_error, rate, false) {
            Ok(w) => {
                log::info!("uscita «{}»: {} Hz stereo (WASAPI)", device_name(device), rate);
                return Ok((OutStream::Win(w), rate, false));
            }
            Err(e) => {
                log::warn!("uscita «{}»: WASAPI diretto rifiutato ({e}), provo con cpal", device_name(device));
                errors.push(e);
            }
        }
    }

    let def = device.default_output_config().map_err(|e| e.to_string())?;
    let native = def.channels().max(1);
    let mut tries: Vec<(u16, cpal::SampleFormat)> = vec![(2.min(native), cpal::SampleFormat::F32), (native, def.sample_format())];
    tries.dedup();
    for (channels, format) in tries {
        let cfg = cpal::StreamConfig { channels, sample_rate: rate, buffer_size: buffer_size(rate) };
        match build_output(device, cfg, format, f.clone(), shared) {
            Ok(stream) => {
                stream.play().map_err(|e| e.to_string())?;
                log::info!("uscita «{}»: {} Hz, {} canali (nativi {}), {:?}", device_name(device), rate, channels, native, format);
                return Ok((OutStream::Cpal(stream), rate, false));
            }
            Err(e) => {
                log::warn!("uscita «{}»: {} canali {:?} rifiutati ({e})", device_name(device), channels, format);
                errors.push(e);
            }
        }
    }
    // 0x8889000A = AUDCLNT_E_DEVICE_IN_USE: un altro programma tiene il dispositivo in modalità esclusiva.
    if errors.iter().any(|e| e.contains("8889000A") || e.contains("-2004287478")) {
        return Err("dispositivo occupato in modalità esclusiva da un altro programma (spesso Voicemeeter: chiudilo dalla tray)".into());
    }
    Err(errors.join(" · "))
}

fn build_output<F>(
    device: &cpal::Device,
    cfg: cpal::StreamConfig,
    format: cpal::SampleFormat,
    f: Arc<Mutex<F>>,
    shared: &Arc<Shared>,
) -> Result<cpal::Stream, String>
where
    F: FnMut(&mut [f32], usize) + Send + 'static,
{
    let ch = cfg.channels as usize;
    let sh = shared.clone();
    let err = move |e| on_stream_error(&sh, e);
    let mut tmp: Vec<f32> = Vec::with_capacity(16_384);
    match format {
        cpal::SampleFormat::F32 => device.build_output_stream(cfg, move |d: &mut [f32], _: &cpal::OutputCallbackInfo| (f.lock())(d, ch), err, None),
        cpal::SampleFormat::I16 => device.build_output_stream(
            cfg,
            move |d: &mut [i16], _: &cpal::OutputCallbackInfo| {
                tmp.resize(d.len(), 0.0);
                (f.lock())(&mut tmp, ch);
                for (o, s) in d.iter_mut().zip(&tmp) {
                    *o = (s.clamp(-1.0, 1.0) * 32_767.0) as i16;
                }
            },
            err,
            None,
        ),
        cpal::SampleFormat::I32 => device.build_output_stream(
            cfg,
            move |d: &mut [i32], _: &cpal::OutputCallbackInfo| {
                tmp.resize(d.len(), 0.0);
                (f.lock())(&mut tmp, ch);
                for (o, s) in d.iter_mut().zip(&tmp) {
                    *o = (s.clamp(-1.0, 1.0) as f64 * 2_147_483_647.0) as i32;
                }
            },
            err,
            None,
        ),
        other => return Err(format!("formato {other} non supportato")),
    }
    .map_err(|e| e.to_string())
}
