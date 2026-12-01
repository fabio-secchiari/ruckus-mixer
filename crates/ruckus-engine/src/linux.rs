//! Parti specifiche di Linux (PulseAudio o PipeWire con pipewire-pulse).
//!
//! - Il **microfono virtuale** non richiede driver: Ruckus crea un "null sink" (dove scrive il mix)
//!   e una sorgente collegata al suo monitor, che Discord e i giochi vedono come microfono.
//! - La **cattura di un programma** registra solo il suo stream con `parec --monitor-stream`.
//!
//! Usa `pactl` e `parec` (pacchetto `pulseaudio-utils`), presenti anche con PipeWire.

use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use parking_lot::Mutex;

use crate::appcapture::AppInfo;
use crate::mixcore::Frame;

/// Nome interno e nome visibile dell'uscita su cui Ruckus scrive il mix per gli altri.
pub const SINK_NAME: &str = "ruckus_mic";
pub const SINK_DESC: &str = "Ruckus-Mic-Virtuale";
/// Nome visibile del microfono da scegliere in Discord e nei giochi.
pub const SOURCE_NAME: &str = "ruckus_mic_input";
pub const SOURCE_DESC: &str = "Ruckus-Microfono";

fn pactl(args: &[&str]) -> Result<String, String> {
    let out = Command::new("pactl")
        .args(args)
        .env("LC_ALL", "C") // etichette in inglese, così si possono leggere
        .output()
        .map_err(|e| format!("pactl non disponibile ({e}): installa il pacchetto pulseaudio-utils"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Crea il microfono virtuale se non c'è già. I moduli restano finché non riavvii il server audio
/// (o il PC): Ruckus li ricrea da solo a ogni avvio.
pub fn ensure_virtual_mic() -> Result<(), String> {
    let sinks = pactl(&["list", "short", "sinks"])?;
    // Alcuni server audio rendono predefinita la nuova uscita appena creata: la rimettiamo com'era,
    // altrimenti tutti i suoni del PC finirebbero nel microfono virtuale.
    let previous_default = pactl(&["get-default-sink"]).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    if !sinks.lines().any(|l| l.split_whitespace().nth(1) == Some(SINK_NAME)) {
        pactl(&[
            "load-module",
            "module-null-sink",
            &format!("sink_name={SINK_NAME}"),
            "rate=48000",
            "channels=2",
            &format!("sink_properties=device.description={SINK_DESC}"),
        ])?;
        log::info!("creato il dispositivo virtuale «{SINK_DESC}»");
    }
    let sources = pactl(&["list", "short", "sources"])?;
    if !sources.lines().any(|l| l.split_whitespace().nth(1) == Some(SOURCE_NAME)) {
        pactl(&[
            "load-module",
            "module-remap-source",
            &format!("master={SINK_NAME}.monitor"),
            &format!("source_name={SOURCE_NAME}"),
            &format!("source_properties=device.description={SOURCE_DESC}"),
        ])?;
        log::info!("creato il microfono virtuale «{SOURCE_DESC}»");
    }
    restore_default(previous_default.as_deref());
    Ok(())
}

fn restore_default(previous: Option<&str>) {
    if let Some(prev) = previous.filter(|p| *p != SINK_NAME) {
        if pactl(&["get-default-sink"]).map(|s| s.trim() != prev).unwrap_or(false) {
            let _ = pactl(&["set-default-sink", prev]);
        }
    }
    // Stesso discorso per il microfono predefinito.
    if let Ok(src) = pactl(&["get-default-source"]) {
        let src = src.trim();
        if src == SOURCE_NAME || src == format!("{SINK_NAME}.monitor") {
            if let Some(real) = pactl(&["list", "short", "sources"]).ok().and_then(|t| {
                t.lines()
                    .filter_map(|l| l.split_whitespace().nth(1).map(str::to_string))
                    .find(|n| !n.starts_with("ruckus_mic") && !n.ends_with(".monitor"))
            }) {
                let _ = pactl(&["set-default-source", &real]);
            }
        }
    }
}

/// Nome della sorgente "monitor" (tutto quello che esce) di un'uscita; `None` = uscita predefinita.
pub fn monitor_of(sink: Option<&str>) -> Option<String> {
    let sink = match sink {
        Some(s) => s.to_string(),
        None => pactl(&["get-default-sink"]).ok()?.trim().to_string(),
    };
    if sink.is_empty() {
        return None;
    }
    Some(if sink.ends_with(".monitor") { sink } else { format!("{sink}.monitor") })
}

#[derive(Debug, Clone, PartialEq)]
struct SinkInput {
    index: u32,
    binary: String,
    pid: u32,
}

/// Legge l'output di `pactl list sink-inputs` (gli stream che stanno suonando).
fn parse_sink_inputs(text: &str) -> Vec<SinkInput> {
    let mut out = Vec::new();
    let mut cur: Option<SinkInput> = None;
    let value = |l: &str| l.split_once('=').map(|(_, v)| v.trim().trim_matches('"').to_string());
    for line in text.lines() {
        let t = line.trim();
        if let Some(idx) = t.strip_prefix("Sink Input #") {
            if let Some(c) = cur.take() {
                out.push(c);
            }
            cur = idx.trim().parse().ok().map(|index| SinkInput { index, binary: String::new(), pid: 0 });
        } else if let Some(c) = cur.as_mut() {
            if t.starts_with("application.process.binary ") {
                c.binary = value(t).unwrap_or_default();
            } else if t.starts_with("application.process.id ") {
                c.pid = value(t).and_then(|v| v.parse().ok()).unwrap_or(0);
            }
        }
    }
    if let Some(c) = cur {
        out.push(c);
    }
    out
}

fn sink_inputs() -> Vec<SinkInput> {
    pactl(&["list", "sink-inputs"]).map(|t| parse_sink_inputs(&t)).unwrap_or_default()
}

pub fn list_audio_apps() -> Vec<AppInfo> {
    let me = std::process::id();
    let mut out: Vec<AppInfo> = Vec::new();
    for s in sink_inputs() {
        if s.binary.is_empty() || s.pid == me || out.iter().any(|a| a.exe == s.binary) {
            continue;
        }
        out.push(AppInfo { exe: s.binary, pid: s.pid });
    }
    out.sort_by_key(|a| a.exe.to_lowercase());
    out
}

fn same_exe(a: &str, b: &str) -> bool {
    let strip = |s: &str| s.trim_end_matches(".exe").to_lowercase();
    strip(a) == strip(b)
}

pub struct AppCapture {
    stop: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
    handle: Option<JoinHandle<()>>,
}

impl AppCapture {
    pub fn start(exe: String, mut tx: rtrb::Producer<Frame>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let child: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));
        let (stop2, child2) = (stop.clone(), child.clone());
        let handle = std::thread::Builder::new()
            .name(format!("cattura {exe}"))
            .spawn(move || {
                while !stop2.load(Ordering::Relaxed) {
                    if let Some(si) = sink_inputs().into_iter().find(|s| same_exe(&s.binary, &exe)) {
                        let spawned = Command::new("parec")
                            .args([
                                &format!("--monitor-stream={}", si.index),
                                "--format=float32le",
                                "--rate=48000",
                                "--channels=2",
                                "--raw",
                                "--latency-msec=10",
                                "--client-name=Ruckus",
                                &format!("--stream-name=Cattura {exe}"),
                            ])
                            .stdout(Stdio::piped())
                            .stderr(Stdio::null())
                            .spawn();
                        match spawned {
                            Ok(mut c) => {
                                log::info!("cattura avviata su «{exe}» (stream {})", si.index);
                                let mut out = c.stdout.take();
                                *child2.lock() = Some(c);
                                let mut buf = [0u8; 4096];
                                let mut rest: Vec<u8> = Vec::with_capacity(8);
                                while let Some(Ok(n)) = out.as_mut().map(|o| o.read(&mut buf)) {
                                    if n == 0 || stop2.load(Ordering::Relaxed) {
                                        break;
                                    }
                                    rest.extend_from_slice(&buf[..n]);
                                    let whole = rest.len() / 8 * 8;
                                    for f in rest[..whole].as_chunks::<8>().0 {
                                        let l = f32::from_le_bytes([f[0], f[1], f[2], f[3]]);
                                        let r = f32::from_le_bytes([f[4], f[5], f[6], f[7]]);
                                        let _ = tx.push([l, r]);
                                    }
                                    rest.drain(..whole);
                                }
                                if let Some(mut c) = child2.lock().take() {
                                    let _ = c.kill();
                                    let _ = c.wait();
                                }
                            }
                            Err(e) => log::warn!("parec non disponibile ({e}): installa pulseaudio-utils"),
                        }
                    }
                    // Il programma non suona o ha chiuso lo stream: riprova tra poco.
                    for _ in 0..20 {
                        if stop2.load(Ordering::Relaxed) {
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(100));
                    }
                }
            })
            .expect("thread di cattura");
        Self { stop, child, handle: Some(handle) }
    }
}

impl Drop for AppCapture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(mut c) = self.child.lock().take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sink_inputs() {
        let text = "Sink Input #42\n\tDriver: protocol-native.c\n\tProperties:\n\t\tapplication.name = \"Brave\"\n\t\tapplication.process.id = \"1234\"\n\t\tapplication.process.binary = \"brave\"\n\nSink Input #43\n\tProperties:\n\t\tapplication.process.binary = \"spotify\"\n";
        let v = parse_sink_inputs(text);
        assert_eq!(v, vec![SinkInput { index: 42, binary: "brave".into(), pid: 1234 }, SinkInput { index: 43, binary: "spotify".into(), pid: 0 }]);
        assert!(same_exe("brave.exe", "Brave"));
    }
}
