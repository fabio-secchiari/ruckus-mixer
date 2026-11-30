//! Uscita audio su Windows tramite WASAPI diretto (crate `wasapi`).
//!
//! cpal costruisce il formato con maschera dei canali `DIRECTOUT` (nessuna posizione degli altoparlanti):
//! con cuffie 7.1 o «CABLE In 16 Ch» Windows non sa come distribuire i canali e rifiuta lo stream
//! (`AUDCLNT_E_UNSUPPORTED_FORMAT`). Qui chiediamo stereo 48 kHz float con la maschera standard
//! e lasciamo che Windows converta verso il formato del dispositivo.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;

use parking_lot::Mutex;
use wasapi::{DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat};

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
pub fn open<F>(id: String, name: String, render: Arc<Mutex<F>>, on_error: Arc<dyn Fn() + Send + Sync>, sample_rate: u32) -> Result<WinOutput, String>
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
                let mut client = dev.get_iaudioclient()?;
                let format = WaveFormat::new(32, 32, SampleType::Float, sample_rate as usize, CHANNELS, None);
                let (period, _) = client.get_device_period()?;
                client.initialize_client(
                    &format,
                    Direction::Render,
                    StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: period },
                    None,
                )?;
                let event = client.set_get_eventhandle()?;
                let render_client = client.get_audiorenderclient()?;
                Ok((client, event, render_client))
            };
            let (client, event, render_client) = match setup() {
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
                let _ = render_client.write_to_device(&vec![0u8; frames as usize * CHANNELS * 4], None);
            }
            if let Err(e) = client.start_stream() {
                let _ = tx.send(Err(e.to_string()));
                return;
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
                bytes.clear();
                for s in &samples {
                    bytes.extend_from_slice(&s.to_le_bytes());
                }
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
