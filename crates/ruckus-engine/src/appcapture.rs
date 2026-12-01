//! Cattura dell'audio di un singolo programma (process loopback, Windows 10 2004+).

use serde::Serialize;

#[cfg(not(target_os = "linux"))]
use crate::mixcore::Frame;

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct AppInfo {
    /// Nome dell'eseguibile, es. `brave.exe`. È quello che si salva nelle impostazioni.
    pub exe: String,
    pub pid: u32,
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread::JoinHandle;
    use std::time::{Duration, Instant};

    use sysinfo::{Pid, ProcessRefreshKind, RefreshKind, System};
    use wasapi::{AudioClient, DeviceEnumerator, Direction, SampleType, SessionState, StreamMode, WaveFormat};

    fn system() -> Option<System> {
        System::new_with_specifics(RefreshKind::nothing().with_processes(ProcessRefreshKind::nothing())).ok()
    }

    /// Programmi che in questo momento hanno una sessione audio aperta.
    pub fn list_audio_apps() -> Vec<AppInfo> {
        let _ = wasapi::initialize_mta();
        let mut out: Vec<AppInfo> = Vec::new();
        let Some(sys) = system() else { return out };
        let Ok(enumerator) = DeviceEnumerator::new() else { return out };
        let Ok(devices) = enumerator.get_device_collection(Direction::Render) else { return out };
        for dev in &devices {
            let Ok(dev) = dev else { continue };
            let Ok(manager) = dev.get_iaudiosessionmanager() else { continue };
            let Ok(sessions) = manager.get_audiosessionenumerator() else { continue };
            for s in &sessions {
                let Ok(s) = s else { continue };
                if s.get_state().map(|st| st == SessionState::Expired).unwrap_or(true) {
                    continue;
                }
                let Ok(pid) = s.get_process_id() else { continue };
                if pid == 0 || pid == std::process::id() {
                    continue;
                }
                if let Some(p) = sys.process(Pid::from_u32(pid)) {
                    let exe = p.name().to_string_lossy().into_owned();
                    if !out.iter().any(|a| a.exe.eq_ignore_ascii_case(&exe)) {
                        out.push(AppInfo { exe, pid });
                    }
                }
            }
        }
        out.sort_by_key(|a| a.exe.to_lowercase());
        out
    }

    /// Il processo "radice" di un programma (i browser ne aprono decine): catturiamo lui e i figli.
    fn find_root_pid(exe: &str) -> Option<u32> {
        let sys = system()?;
        let matches: Vec<_> = sys.processes().values().filter(|p| p.name().to_string_lossy().eq_ignore_ascii_case(exe)).collect();
        matches
            .iter()
            .find(|p| p.parent().and_then(|pp| sys.process(pp)).map(|pp| !pp.name().to_string_lossy().eq_ignore_ascii_case(exe)).unwrap_or(true))
            .or(matches.first())
            .map(|p| p.pid().as_u32())
    }

    pub struct AppCapture {
        stop: Arc<AtomicBool>,
        handle: Option<JoinHandle<()>>,
    }

    impl AppCapture {
        pub fn start(exe: String, mut tx: rtrb::Producer<Frame>) -> Self {
            let stop = Arc::new(AtomicBool::new(false));
            let stop2 = stop.clone();
            let handle = std::thread::Builder::new()
                .name(format!("cattura {exe}"))
                .spawn(move || {
                    let _ = wasapi::initialize_mta();
                    while !stop2.load(Ordering::Relaxed) {
                        match find_root_pid(&exe) {
                            Some(pid) => {
                                if let Err(e) = capture(pid, &mut tx, &stop2) {
                                    log::info!("cattura di {exe} interrotta: {e}");
                                }
                            }
                            None => log::debug!("{exe} non è in esecuzione, riprovo"),
                        }
                        // Il programma non c'è o si è chiuso: riprova tra poco.
                        for _ in 0..20 {
                            if stop2.load(Ordering::Relaxed) {
                                return;
                            }
                            std::thread::sleep(Duration::from_millis(100));
                        }
                    }
                })
                .expect("thread di cattura");
            Self { stop, handle: Some(handle) }
        }
    }

    impl Drop for AppCapture {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
        }
    }

    fn capture(pid: u32, tx: &mut rtrb::Producer<Frame>, stop: &AtomicBool) -> Result<(), Box<dyn std::error::Error>> {
        let format = WaveFormat::new(32, 32, SampleType::Float, 48_000, 2, None);
        let block = format.get_blockalign() as usize;
        let mut client = AudioClient::new_application_loopback_client(pid, true)?;
        client.initialize_client(&format, Direction::Capture, StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 200_000 }, None)?;
        let event = client.set_get_eventhandle()?;
        let cap = client.get_audiocaptureclient()?;
        client.start_stream()?;
        log::info!("cattura avviata sul processo {pid}");
        let mut bytes = vec![0u8; 48_000 * block];
        let mut last_alive_check = Instant::now();
        let sys_check = |pid: u32| system().map(|s| s.process(Pid::from_u32(pid)).is_some()).unwrap_or(true);
        while !stop.load(Ordering::Relaxed) {
            if event.wait_for_event(200).is_err() && last_alive_check.elapsed() > Duration::from_secs(2) {
                last_alive_check = Instant::now();
                if !sys_check(pid) {
                    break;
                }
            }
            while let Some(n) = cap.get_next_packet_size()? {
                if n == 0 {
                    break;
                }
                let need = n as usize * block;
                if bytes.len() < need {
                    bytes.resize(need, 0);
                }
                let (frames, _) = cap.read_from_device(&mut bytes[..need])?;
                for f in bytes[..frames as usize * block].as_chunks::<8>().0 {
                    let l = f32::from_le_bytes([f[0], f[1], f[2], f[3]]);
                    let r = f32::from_le_bytes([f[4], f[5], f[6], f[7]]);
                    let _ = tx.push([l, r]); // coda piena = il mixer non sta leggendo: scartiamo
                }
            }
        }
        let _ = client.stop_stream();
        Ok(())
    }
}

#[cfg(target_os = "linux")]
mod imp {
    pub use crate::linux::{list_audio_apps, AppCapture};
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use super::*;

    pub fn list_audio_apps() -> Vec<AppInfo> {
        Vec::new()
    }

    pub struct AppCapture;

    impl AppCapture {
        pub fn start(exe: String, _tx: rtrb::Producer<Frame>) -> Self {
            log::warn!("la cattura delle app ({exe}) non è disponibile su questo sistema");
            AppCapture
        }
    }
}

pub use imp::{list_audio_apps, AppCapture};
