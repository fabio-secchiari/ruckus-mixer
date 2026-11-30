//! Stato condiviso dell'app: motore, scorciatoie, libreria, impostazioni.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use parking_lot::{Mutex, RwLock};
use ruckus_engine::soundboard::Library;
use ruckus_engine::{sound_key, Engine, PlayMode};
use ruckus_hotkeys::{Binding, Hotkeys};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::settings::Settings;

pub struct AppState {
    pub engine: Engine,
    pub hotkeys: OnceLock<Hotkeys>,
    /// Tutto tranne `audio`, che vive nel motore ([`Engine::config`]).
    pub settings: Mutex<Settings>,
    pub library: RwLock<Arc<Library>>,
    pub key_to_id: RwLock<HashMap<u64, String>>,
    pub library_loading: AtomicBool,
    pub dirty: AtomicBool,
    pub path: PathBuf,
}

#[derive(Serialize, Clone)]
pub struct LibraryPayload {
    pub root: Option<String>,
    pub sounds: Vec<ruckus_engine::SoundInfo>,
    pub loading: bool,
}

impl AppState {
    pub fn new(settings: Settings, path: PathBuf) -> Self {
        let engine = Engine::start(settings.audio.clone());
        Self {
            engine,
            hotkeys: OnceLock::new(),
            settings: Mutex::new(settings),
            library: RwLock::new(Arc::new(Library::default())),
            key_to_id: RwLock::new(HashMap::new()),
            library_loading: AtomicBool::new(false),
            dirty: AtomicBool::new(false),
            path,
        }
    }

    /// Le impostazioni complete, con la parte audio aggiornata dal motore.
    pub fn full_settings(&self) -> Settings {
        let mut s = self.settings.lock().clone();
        s.audio = self.engine.config();
        s
    }

    pub fn mark_dirty(&self) {
        self.dirty.store(true, Ordering::Relaxed);
    }

    pub fn save_if_dirty(&self) {
        if self.dirty.swap(false, Ordering::Relaxed) {
            if let Err(e) = self.full_settings().save(&self.path) {
                log::error!("salvataggio impostazioni fallito: {e}");
                self.dirty.store(true, Ordering::Relaxed);
            }
        }
    }

    /// Manda al gestore scorciatoie il profilo attivo e le opzioni.
    pub fn apply_hotkeys(&self) {
        let Some(hk) = self.hotkeys.get() else { return };
        let s = self.settings.lock();
        let bindings = s
            .hotkeys
            .active_profile()
            .map(|p| p.bindings.iter().map(|(a, k)| Binding { action: a.clone(), keys: k.clone() }).collect())
            .unwrap_or_default();
        hk.set_bindings(bindings);
        hk.set_options(s.hotkeys.options);
    }

    pub fn library_payload(&self) -> LibraryPayload {
        let lib = self.library.read().clone();
        let root =
            lib.root().map(|p| p.display().to_string()).or_else(|| self.settings.lock().library.root.as_ref().map(|p| p.display().to_string()));
        LibraryPayload { root, sounds: lib.sounds().to_vec(), loading: self.library_loading.load(Ordering::Relaxed) }
    }

    pub fn play(&self, id: &str) {
        let Some(data) = self.library.read().get(id) else { return };
        let (cfg, toggle) = {
            let s = self.settings.lock();
            (s.library.sounds.get(id).copied().unwrap_or_default(), s.library.press_again_stops)
        };
        self.engine.play(sound_key(id), data, cfg.volume_db, cfg.mode, toggle);
    }

    pub fn release(&self, id: &str) {
        let mode = self.settings.lock().library.sounds.get(id).map(|s| s.mode).unwrap_or_default();
        if mode == PlayMode::Hold {
            self.engine.stop_sound(sound_key(id));
        }
    }
}

/// Ricarica la libreria in un thread a parte e avvisa la UI quando ha finito.
pub fn reload_library(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Some(root) = state.settings.lock().library.root.clone() else { return };
    if state.library_loading.swap(true, Ordering::Relaxed) {
        return;
    }
    let _ = app.emit("library", state.library_payload());
    let app = app.clone();
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        if let Err(e) = std::fs::create_dir_all(&root) {
            log::warn!("cartella soundboard non creabile: {e}");
        }
        let prev = state.library.read().clone();
        let lib = Library::load_with(&root, Some(&prev));
        *state.key_to_id.write() = lib.sounds().iter().map(|s| (sound_key(&s.id), s.id.clone())).collect();
        *state.library.write() = Arc::new(lib);
        state.library_loading.store(false, Ordering::Relaxed);
        let _ = app.emit("library", state.library_payload());
    });
}

/// Controlla se nella cartella sono stati aggiunti o tolti file (costa solo un elenco della cartella).
pub fn library_changed(state: &AppState) -> bool {
    let lib = state.library.read().clone();
    let Some(root) = state.settings.lock().library.root.clone() else { return false };
    if lib.root() != Some(root.as_path()) {
        return true;
    }
    let now: Vec<String> = Library::scan(&root).into_iter().map(|s| s.id).collect();
    let before: Vec<&str> = lib.sounds().iter().map(|s| s.id.as_str()).collect();
    now.len() != before.len() || now.iter().zip(before).any(|(a, b)| a != b)
}
