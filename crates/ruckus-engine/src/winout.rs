//! Uscita audio su Windows tramite WASAPI diretto (crate `wasapi`).
//!
//! cpal costruisce il formato con maschera dei canali `DIRECTOUT` (nessuna posizione degli altoparlanti):
//! con cuffie 7.1 o «CABLE In 16 Ch» Windows non sa come distribuire i canali e rifiuta lo stream
//! (`AUDCLNT_E_UNSUPPORTED_FORMAT`). Qui chiediamo stereo 48 kHz float con la maschera standard
//! e lasciamo che Windows converta verso il formato del dispositivo.
//!
//! Il mic virtuale può essere aperto in **modalità esclusiva**: lo stream scavalca il mixer di Windows,
//! quindi chi cattura «l'audio di tutte le app» (Discord quando condividi lo schermo intero, OBS
//! con la cattura per applicazione) non lo vede e la tua voce non finisce due volte nello stream.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;

use parking_lot::Mutex;
use wasapi::{AudioClient, DeviceEnumerator, Direction, SampleType, StreamMode, WasapiError, WaveFormat};

pub const CHANNELS: usize = 2;

pub struct WinOutput {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Drop for WinOutput {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

type Res<T> = Result<T, Box<dyn std::error::Error>>;

fn find_device(id: &str, name: &str) -> Res<wasapi::Device> {
    let en = DeviceEnumerator::new()?;
    if let Ok(d) = en.get_device(id) {
        return Ok(d);
    }
    for d in &en.get_device_collection(Direction::Render)? {
        let d = d?;
        if d.get_friendlyname().map(|n| n == name).unwrap_or(false) {
            return Ok(d);
        }
    }
    Err(format!("dispositivo «{name}» non trovato").into())
}

/// Formato dei campioni scritti nel dispositivo.
#[derive(Clone, Copy, Debug)]
enum Sample {
    F32,
    I32,
    I24,
    I16,
}

impl Sample {
    fn bytes(self) -> usize {
        match self {
            Sample::F32 | Sample::I32 => 4,
            Sample::I24 => 3,
            Sample::I16 => 2,
        }
    }

    fn format(self, rate: u32) -> WaveFormat {
        let (store, valid, ty) = match self {
            Sample::F32 => (32, 32, SampleType::Float),
            Sample::I32 => (32, 32, SampleType::Int),
            Sample::I24 => (24, 24, SampleType::Int),
            Sample::I16 => (16, 16, SampleType::Int),
        };
        WaveFormat::new(store, valid, ty, rate as usize, CHANNELS, None)
    }

    fn encode(self, samples: &[f32], out: &mut Vec<u8>) {
        out.clear();
        for &s in samples {
            let c = s.clamp(-1.0, 1.0) as f64;
            match self {
                Sample::F32 => out.extend_from_slice(&s.to_le_bytes()),
                Sample::I32 => out.extend_from_slice(&((c * 2_147_483_647.0) as i32).to_le_bytes()),
                Sample::I24 => out.extend_from_slice(&((c * 8_388_607.0) as i32).to_le_bytes()[..3]),
                Sample::I16 => out.extend_from_slice(&((c * 32_767.0) as i16).to_le_bytes()),
            }
        }
    }
}

/// Inizializza il client in modalità esclusiva, provando i formati più comuni.
/// Il periodo è di circa 10 ms; se il driver lo vuole allineato diversamente, si riprova con il suo.
fn init_exclusive(dev: &wasapi::Device, rate: u32) -> Res<(AudioClient, Sample)> {
    let mut last: Option<Box<dyn std::error::Error>> = None;
    for sample in [Sample::F32, Sample::I32, Sample::I24, Sample::I16] {
        let mut client = dev.get_iaudioclient()?;
        let format = match client.is_supported_exclusive_with_quirks(&sample.format(rate)) {
            Ok(f) => f,
            Err(e) => {
                last = Some(e.into());
                continue;
            }
        };
        let period = client.calculate_aligned_period_near(100_000, Some(128), &format)?;
        let mode = StreamMode::EventsExclusive { period_hns: period };
        match client.initialize_client(&format, Direction::Render, mode, None) {
            Ok(()) => return Ok((client, sample)),
            Err(WasapiError::Windows(w)) if w.code().0 as u32 == 0x8889_0019 => {
                let frames = client.get_buffer_size()?;
                let aligned = wasapi::calculate_period_100ns(frames as i64, rate as i64);
                let mut client = dev.get_iaudioclient()?;
                client.initialize_client(&format, Direction::Render, StreamMode::EventsExclusive { period_hns: aligned }, None)?;
                return Ok((client, sample));
            }
            Err(e) => last = Some(e.into()),
        }
    }
    Err(last.unwrap_or_else(|| "nessun formato accettato in modalità esclusiva".into()))
}

fn raise_priority() {
    use windows::core::w;
    use windows::Win32::System::Threading::AvSetMmThreadCharacteristicsW;
    let mut idx = 0u32;
    // "Pro Audio": priorità del servizio multimediale di Windows per l'audio in tempo reale.
    if unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut idx) }.is_err() {
        log::warn!("impossibile alzare la priorità del thread audio");
    }
}

/// Apre l'uscita e avvia il suo thread. `render` riceve un buffer interleaved stereo da riempire.
/// `on_error` viene chiamato se il dispositivo sparisce mentre suona.
/// Con `exclusive` il dispositivo viene preso in modalità esclusiva (vedi la nota in cima al file).
pub fn open<F>(
    id: String,
    name: String,
    render: Arc<Mutex<F>>,
    on_error: Arc<dyn Fn() + Send + Sync>,
    sample_rate: u32,
    exclusive: bool,
) -> Result<WinOutput, String>
where
    F: FnMut(&mut [f32], usize) + Send + 'static,
{
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    let (tx, rx) = mpsc::channel::<Result<(), String>>();
    let handle = std::thread::Builder::new()
        .name(format!("uscita {name}"))
        .spawn(move || {
            let _ = wasapi::initialize_mta();
            raise_priority();
            let setup = || -> Res<_> {
                let dev = find_device(&id, &name)?;
                let (client, sample) = if exclusive {
                    init_exclusive(&dev, sample_rate)?
                } else {
                    let mut client = dev.get_iaudioclient()?;
                    let format = Sample::F32.format(sample_rate);
                    let (period, _) = client.get_device_period()?;
                    client.initialize_client(
                        &format,
                        Direction::Render,
                        StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: period },
                        None,
                    )?;
                    (client, Sample::F32)
                };
                let event = client.set_get_eventhandle()?;
                let render_client = client.get_audiorenderclient()?;
                Ok((client, sample, event, render_client))
            };
            let (client, sample, event, render_client) = match setup() {
                Ok(x) => x,
                Err(e) => {
                    let _ = tx.send(Err(e.to_string()));
                    return;
                }
            };
            let mut samples: Vec<f32> = Vec::with_capacity(48_000);
            let mut bytes: Vec<u8> = Vec::with_capacity(48_000 * 4);
            // Primo riempimento a silenzio, poi avvio.
            if let Ok(frames) = client.get_available_space_in_frames() {
                let _ = render_client.write_to_device(&vec![0u8; frames as usize * CHANNELS * sample.bytes()], None);
            }
            if let Err(e) = client.start_stream() {
                let _ = tx.send(Err(e.to_string()));
                return;
            }
            if exclusive {
                log::info!("uscita «{name}»: modalità esclusiva, {sample:?}");
            }
            let _ = tx.send(Ok(()));
            while !stop2.load(Ordering::Relaxed) {
                if event.wait_for_event(1000).is_err() {
                    log::warn!("uscita «{name}»: nessun evento dal dispositivo, riavvio");
                    on_error();
                    break;
                }
                let frames = match client.get_available_space_in_frames() {
                    Ok(f) => f as usize,
                    Err(e) => {
                        log::warn!("uscita «{name}»: {e}");
                        on_error();
                        break;
                    }
                };
                if frames == 0 {
                    continue;
                }
                samples.resize(frames * CHANNELS, 0.0);
                (render.lock())(&mut samples, CHANNELS);
                sample.encode(&samples, &mut bytes);
                if let Err(e) = render_client.write_to_device(&bytes, None) {
                    log::warn!("uscita «{name}»: {e}");
                    on_error();
                    break;
                }
            }
            let _ = client.stop_stream();
        })
        .map_err(|e| e.to_string())?;
    match rx.recv() {
        Ok(Ok(())) => Ok(WinOutput { stop, handle: Some(handle) }),
        Ok(Err(e)) => {
            let _ = handle.join();
            Err(e)
        }
        Err(_) => Err("il thread d'uscita si è chiuso all'avvio".into()),
    }
}
