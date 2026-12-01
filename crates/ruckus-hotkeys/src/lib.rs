//! Scorciatoie globali per Ruckus.
//!
//! I tasti si chiamano come `KeyboardEvent.code` del browser (`ControlRight`, `Numpad1`, `F13`…):
//! sono nomi di posizione fisica, quindi uguali con tastiera italiana o americana, e la UI
//! li può mostrare senza tabelle in più.
//!
//! Su Windows si usa un hook `WH_KEYBOARD_LL`: funziona anche con un gioco a schermo intero
//! in primo piano e distingue Ctrl destro da sinistro, cosa che `RegisterHotKey` non sa fare.

#[cfg(target_os = "linux")]
mod linux;
mod matcher;
#[cfg(windows)]
mod win;

pub use matcher::{is_modifier, Binding, Matcher, Outcome, TriggerMode};

use std::sync::Arc;

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

/// Cosa succede quando l'utente preme qualcosa.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HotkeyEvent {
    /// Una scorciatoia è stata premuta.
    Pressed { action: String },
    /// Il tasto principale di una scorciatoia è stato rilasciato (serve ai suoni "tieni premuto").
    Released { action: String },
    /// In modalità registrazione: la combinazione premuta.
    Recorded { combo: Vec<String> },
    /// Registrazione annullata con Esc.
    RecordCancelled,
    /// Un tasto premuto o rilasciato (solo con [`Hotkeys::set_monitor`] attivo).
    Key { code: String, down: bool },
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct HotkeyOptions {
    /// Se falso le scorciatoie sono ignorate (comodo mentre scrivi in chat).
    pub enabled: bool,
    /// Il tasto principale di una scorciatoia non arriva al programma in primo piano.
    pub swallow: bool,
    pub mode: TriggerMode,
    /// Tempo massimo tra tasto guida e secondo tasto in modalità sequenza.
    pub sequence_timeout_ms: u32,
}

impl Default for HotkeyOptions {
    fn default() -> Self {
        Self { enabled: true, swallow: true, mode: TriggerMode::Chord, sequence_timeout_ms: 1500 }
    }
}

#[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
pub(crate) struct Shared {
    /// Matcher principale: riceve i tasti da Raw Input (affidabile, ma non può bloccare i tasti).
    pub matcher: Mutex<Matcher>,
    /// Matcher dell'hook: decide quali tasti bloccare. Gli eventi dei tasti bloccati li manda lui,
    /// perché un tasto bloccato dall'hook non arriva più a Raw Input.
    pub hook_matcher: Mutex<Matcher>,
    pub tx: crossbeam_channel::Sender<HotkeyEvent>,
    /// Se vero l'hook manda anche ogni tasto premuto/rilasciato (pannello «Tasti premuti ora»).
    pub monitor: std::sync::atomic::AtomicBool,
    /// Tasti visti dall'hook, per la diagnostica nel log.
    pub seen: std::sync::atomic::AtomicU32,
}

/// Gestore delle scorciatoie. Finché esiste, l'hook è attivo.
pub struct Hotkeys {
    shared: Arc<Shared>,
    #[cfg(windows)]
    hook: Option<win::HookThread>,
    #[cfg(target_os = "linux")]
    evdev: linux::EvdevListener,
    _dispatch: std::thread::JoinHandle<()>,
}

impl Hotkeys {
    /// Avvia l'ascolto. `on_event` viene chiamato su un thread dedicato, mai dentro l'hook.
    pub fn start(on_event: impl Fn(HotkeyEvent) + Send + 'static) -> Self {
        let (tx, rx) = crossbeam_channel::unbounded::<HotkeyEvent>();
        let shared = Arc::new(Shared {
            matcher: Mutex::new(Matcher::default()),
            hook_matcher: Mutex::new(Matcher::default()),
            tx,
            monitor: Default::default(),
            seen: Default::default(),
        });
        let weak = Arc::downgrade(&shared);
        let dispatch = std::thread::Builder::new()
            .name("ruckus scorciatoie".into())
            .spawn(move || {
                for ev in rx {
                    // Una registrazione chiusa da uno dei due percorsi va chiusa anche nell'altro.
                    if matches!(ev, HotkeyEvent::Recorded { .. } | HotkeyEvent::RecordCancelled) {
                        if let Some(sh) = weak.upgrade() {
                            sh.matcher.lock().cancel_recording();
                            sh.hook_matcher.lock().cancel_recording();
                        }
                    }
                    on_event(ev);
                }
            })
            .expect("thread scorciatoie");
        #[cfg(windows)]
        let hook = match win::HookThread::start(shared.clone()) {
            Ok(h) => Some(h),
            Err(e) => {
                log::error!("impossibile installare l'hook di tastiera: {e}");
                None
            }
        };
        #[cfg(target_os = "linux")]
        let evdev = linux::EvdevListener::start(shared.clone());
        #[cfg(not(any(windows, target_os = "linux")))]
        log::warn!("scorciatoie globali non ancora disponibili su questo sistema");
        Hotkeys {
            shared,
            #[cfg(windows)]
            hook,
            #[cfg(target_os = "linux")]
            evdev,
            _dispatch: dispatch,
        }
    }

    /// `true` se le scorciatoie globali sono attive.
    pub fn is_global(&self) -> bool {
        #[cfg(windows)]
        {
            self.hook.is_some()
        }
        #[cfg(target_os = "linux")]
        {
            self.evdev.active()
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            false
        }
    }

    /// Se le scorciatoie globali non funzionano, cosa deve fare l'utente.
    pub fn note(&self) -> Option<String> {
        #[cfg(target_os = "linux")]
        {
            self.evdev.note()
        }
        #[cfg(windows)]
        {
            self.hook.is_none().then(|| "Impossibile leggere la tastiera globale: controlla il log.".to_string())
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            Some("Scorciatoie globali non ancora disponibili su questo sistema.".to_string())
        }
    }

    /// `true` se si può impedire che i tasti delle scorciatoie arrivino agli altri programmi.
    pub fn can_block(&self) -> bool {
        cfg!(windows)
    }

    pub fn set_bindings(&self, bindings: Vec<Binding>) {
        self.shared.hook_matcher.lock().set_bindings(bindings.clone());
        self.shared.matcher.lock().set_bindings(bindings);
    }

    pub fn set_options(&self, opts: HotkeyOptions) {
        self.shared.hook_matcher.lock().set_options(opts);
        self.shared.matcher.lock().set_options(opts);
    }

    /// La prossima combinazione premuta non attiva nulla: viene restituita come [`HotkeyEvent::Recorded`].
    pub fn start_recording(&self) {
        self.shared.hook_matcher.lock().start_recording();
        self.shared.matcher.lock().start_recording();
    }

    /// Attiva o disattiva l'invio di ogni tasto come [`HotkeyEvent::Key`].
    pub fn set_monitor(&self, on: bool) {
        self.shared.monitor.store(on, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn cancel_recording(&self) {
        self.shared.hook_matcher.lock().cancel_recording();
        self.shared.matcher.lock().cancel_recording();
    }
}
