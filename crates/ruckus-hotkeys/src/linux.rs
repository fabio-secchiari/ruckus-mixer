//! Tastiera globale su Linux: lettura diretta dei dispositivi in `/dev/input` (evdev).
//!
//! Funziona sia su X11 sia su Wayland, anche con un gioco a schermo intero, e distingue
//! destra/sinistra e il tastierino. Due limiti, dovuti a Linux e non a Ruckus:
//! - l'utente deve poter leggere `/dev/input/event*`: di solito basta essere nel gruppo `input`
//!   (`sudo usermod -aG input $USER`, poi uscire e rientrare);
//! - i tasti non si possono bloccare: arrivano comunque anche al programma in primo piano.

use std::collections::HashSet;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use evdev::{EventType, KeyCode};
use parking_lot::Mutex;

use crate::{HotkeyEvent, Shared};

pub struct EvdevListener {
    stop: Arc<AtomicBool>,
    pub(crate) state: Arc<ListenerState>,
}

#[derive(Default)]
pub(crate) struct ListenerState {
    pub keyboards: AtomicUsize,
    pub denied: AtomicUsize,
}

impl Drop for EvdevListener {
    fn drop(&mut self) {
        // I thread di lettura restano bloccati sulla read: si chiudono con il processo.
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl EvdevListener {
    pub fn start(shared: Arc<Shared>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let state = Arc::new(ListenerState::default());
        let opened: Arc<Mutex<HashSet<PathBuf>>> = Arc::default();
        // Prima scansione subito, così sappiamo già se abbiamo i permessi.
        scan(&shared, &opened, &state, &stop);
        let (sh, op, st, sp) = (shared, opened, state.clone(), stop.clone());
        std::thread::Builder::new()
            .name("ruckus tastiere".into())
            .spawn(move || {
                // Riscansiona ogni tanto: tastiere collegate dopo l'avvio.
                while !sp.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_secs(3));
                    scan(&sh, &op, &st, &sp);
                }
            })
            .expect("thread tastiere");
        let n = state.keyboards.load(Ordering::Relaxed);
        if n > 0 {
            log::info!("tastiera: {n} tastiere lette da /dev/input");
        } else if state.denied.load(Ordering::Relaxed) > 0 {
            log::warn!("tastiera: permesso negato su /dev/input: aggiungi l'utente al gruppo «input» per le scorciatoie globali");
        } else {
            log::warn!("tastiera: nessuna tastiera trovata in /dev/input");
        }
        Self { stop, state }
    }

    pub fn active(&self) -> bool {
        self.state.keyboards.load(Ordering::Relaxed) > 0
    }

    pub fn note(&self) -> Option<String> {
        if self.active() {
            None
        } else if self.state.denied.load(Ordering::Relaxed) > 0 {
            Some(
                "Per le scorciatoie globali Linux richiede l'accesso alla tastiera: esegui «sudo usermod -aG input $USER», poi esci e rientra."
                    .into(),
            )
        } else {
            Some("Nessuna tastiera trovata in /dev/input.".into())
        }
    }
}

fn scan(shared: &Arc<Shared>, opened: &Arc<Mutex<HashSet<PathBuf>>>, state: &Arc<ListenerState>, stop: &Arc<AtomicBool>) {
    let Ok(dir) = std::fs::read_dir("/dev/input") else { return };
    let mut denied = 0;
    for e in dir.flatten() {
        let path = e.path();
        if !path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("event")) || opened.lock().contains(&path) {
            continue;
        }
        let mut dev = match evdev::raw_stream::RawDevice::open(&path) {
            Ok(d) => d,
            Err(e) if e.kind() == ErrorKind::PermissionDenied => {
                denied += 1;
                continue;
            }
            Err(_) => continue,
        };
        // Solo le tastiere vere (mouse, joystick e tasti di accensione hanno pochi tasti).
        let is_keyboard =
            dev.supported_keys().is_some_and(|k| k.contains(KeyCode::KEY_A) && k.contains(KeyCode::KEY_SPACE) && k.contains(KeyCode::KEY_ENTER));
        if !is_keyboard {
            continue;
        }
        log::info!("tastiera: leggo «{}» ({})", dev.name().unwrap_or("?"), path.display());
        opened.lock().insert(path.clone());
        state.keyboards.fetch_add(1, Ordering::Relaxed);
        let (sh, op, st, sp) = (shared.clone(), opened.clone(), state.clone(), stop.clone());
        let _ = std::thread::Builder::new().name("ruckus tastiera".into()).spawn(move || {
            while !sp.load(Ordering::Relaxed) {
                match dev.fetch_events() {
                    Ok(events) => {
                        for ev in events {
                            if ev.event_type() != EventType::KEY {
                                continue;
                            }
                            if let Some(name) = code_name(ev.code()) {
                                // 1 = premuto, 2 = ripetizione automatica, 0 = rilasciato
                                handle(&sh, name, ev.value() != 0);
                            }
                        }
                    }
                    Err(_) => break, // tastiera scollegata
                }
            }
            op.lock().remove(&path);
            st.keyboards.fetch_sub(1, Ordering::Relaxed);
        });
    }
    state.denied.store(denied, Ordering::Relaxed);
}

fn handle(shared: &Shared, name: &'static str, down: bool) {
    if shared.seen.fetch_add(1, Ordering::Relaxed) < 3 {
        log::info!("tastiera: ricevuto {name} ({})", if down { "giù" } else { "su" });
    }
    if shared.monitor.load(Ordering::Relaxed) {
        let _ = shared.tx.send(HotkeyEvent::Key { code: name.to_string(), down });
    }
    let now = Instant::now();
    let outcome = {
        let mut m = shared.matcher.lock();
        if down {
            m.key_down(name, now)
        } else {
            m.key_up(name, now)
        }
    };
    for ev in outcome.events {
        let _ = shared.tx.send(ev);
    }
}

/// Codice evdev (`linux/input-event-codes.h`) -> nome `KeyboardEvent.code`.
pub fn code_name(code: u16) -> Option<&'static str> {
    const LETTERS: [(u16, &str); 26] = [
        (30, "KeyA"),
        (48, "KeyB"),
        (46, "KeyC"),
        (32, "KeyD"),
        (18, "KeyE"),
        (33, "KeyF"),
        (34, "KeyG"),
        (35, "KeyH"),
        (23, "KeyI"),
        (36, "KeyJ"),
        (37, "KeyK"),
        (38, "KeyL"),
        (50, "KeyM"),
        (49, "KeyN"),
        (24, "KeyO"),
        (25, "KeyP"),
        (16, "KeyQ"),
        (19, "KeyR"),
        (31, "KeyS"),
        (20, "KeyT"),
        (22, "KeyU"),
        (47, "KeyV"),
        (17, "KeyW"),
        (45, "KeyX"),
        (21, "KeyY"),
        (44, "KeyZ"),
    ];
    const FKEYS: [&str; 12] = ["F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12"];
    const FKEYS2: [&str; 12] = ["F13", "F14", "F15", "F16", "F17", "F18", "F19", "F20", "F21", "F22", "F23", "F24"];
    const DIGITS: [&str; 10] = ["Digit1", "Digit2", "Digit3", "Digit4", "Digit5", "Digit6", "Digit7", "Digit8", "Digit9", "Digit0"];
    if let Some((_, n)) = LETTERS.iter().find(|(c, _)| *c == code) {
        return Some(n);
    }
    Some(match code {
        2..=11 => DIGITS[(code - 2) as usize],
        59..=68 => FKEYS[(code - 59) as usize],
        87 => "F11",
        88 => "F12",
        183..=194 => FKEYS2[(code - 183) as usize],
        1 => "Escape",
        12 => "Minus",
        13 => "Equal",
        14 => "Backspace",
        15 => "Tab",
        26 => "BracketLeft",
        27 => "BracketRight",
        28 => "Enter",
        29 => "ControlLeft",
        39 => "Semicolon",
        40 => "Quote",
        41 => "Backquote",
        42 => "ShiftLeft",
        43 => "Backslash",
        51 => "Comma",
        52 => "Period",
        53 => "Slash",
        54 => "ShiftRight",
        55 => "NumpadMultiply",
        56 => "AltLeft",
        57 => "Space",
        58 => "CapsLock",
        69 => "NumLock",
        70 => "ScrollLock",
        71 => "Numpad7",
        72 => "Numpad8",
        73 => "Numpad9",
        74 => "NumpadSubtract",
        75 => "Numpad4",
        76 => "Numpad5",
        77 => "Numpad6",
        78 => "NumpadAdd",
        79 => "Numpad1",
        80 => "Numpad2",
        81 => "Numpad3",
        82 => "Numpad0",
        83 => "NumpadDecimal",
        86 => "IntlBackslash",
        96 => "NumpadEnter",
        97 => "ControlRight",
        98 => "NumpadDivide",
        99 => "PrintScreen",
        100 => "AltRight",
        102 => "Home",
        103 => "ArrowUp",
        104 => "PageUp",
        105 => "ArrowLeft",
        106 => "ArrowRight",
        107 => "End",
        108 => "ArrowDown",
        109 => "PageDown",
        110 => "Insert",
        111 => "Delete",
        113 => "AudioVolumeMute",
        114 => "AudioVolumeDown",
        115 => "AudioVolumeUp",
        119 => "Pause",
        121 => "NumpadComma",
        125 => "MetaLeft",
        126 => "MetaRight",
        127 => "ContextMenu",
        163 => "MediaTrackNext",
        164 => "MediaPlayPause",
        165 => "MediaTrackPrevious",
        166 => "MediaStop",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::code_name;

    #[test]
    fn maps_common_keys() {
        assert_eq!(code_name(97), Some("ControlRight"));
        assert_eq!(code_name(29), Some("ControlLeft"));
        assert_eq!(code_name(79), Some("Numpad1"));
        assert_eq!(code_name(2), Some("Digit1"));
        assert_eq!(code_name(11), Some("Digit0"));
        assert_eq!(code_name(30), Some("KeyA"));
        assert_eq!(code_name(183), Some("F13"));
        assert_eq!(code_name(9999), None);
    }
}
