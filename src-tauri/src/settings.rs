//! Impostazioni salvate su disco (`settings.json` nella cartella dati dell'app).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ruckus_engine::{EngineConfig, PlayMode};
use ruckus_hotkeys::HotkeyOptions;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Settings {
    pub audio: EngineConfig,
    pub library: LibrarySettings,
    pub hotkeys: HotkeySettings,
    pub app: AppSettings,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct LibrarySettings {
    pub root: Option<PathBuf>,
    /// Impostazioni per suono, con chiave l'id (percorso relativo).
    pub sounds: BTreeMap<String, SoundSettings>,
    /// Ripremere il tasto di un suono che sta suonando lo ferma invece di farlo ripartire.
    pub press_again_stops: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(default)]
pub struct SoundSettings {
    pub volume_db: f32,
    pub mode: PlayMode,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Profile {
    pub id: String,
    pub name: String,
    /// Azione -> tasti. Azioni: `sound:<id>`, `stop_all`, `mute_mic`, `toggle_compact`, `next_profile`, `show_window`.
    pub bindings: BTreeMap<String, Vec<String>>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct HotkeySettings {
    pub active: String,
    pub profiles: Vec<Profile>,
    pub options: HotkeyOptions,
}

fn keys(k: &[&str]) -> Vec<String> {
    k.iter().map(|s| s.to_string()).collect()
}

impl Default for HotkeySettings {
    fn default() -> Self {
        let mut b = BTreeMap::new();
        b.insert("stop_all".into(), keys(&["ControlRight", "Numpad0"]));
        b.insert("mute_mic".into(), keys(&["ControlRight", "NumpadDecimal"]));
        b.insert("toggle_compact".into(), keys(&["ControlRight", "NumpadEnter"]));
        b.insert("next_profile".into(), keys(&["ControlRight", "NumpadAdd"]));
        Self {
            active: "tastierino".into(),
            profiles: vec![Profile { id: "tastierino".into(), name: "Tastierino".into(), bindings: b }],
            options: HotkeyOptions::default(),
        }
    }
}

impl HotkeySettings {
    pub fn active_profile(&self) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == self.active).or(self.profiles.first())
    }

    pub fn active_profile_mut(&mut self) -> Option<&mut Profile> {
        let id = self.active_profile()?.id.clone();
        self.profiles.iter_mut().find(|p| p.id == id)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct AppSettings {
    /// La X della finestra la nasconde nella tray invece di chiudere.
    pub close_to_tray: bool,
    /// Tema attivo: `builtin:<id>` oppure `file:<nome>.json` nella cartella dei temi.
    pub theme: String,
    /// Controlla da solo se c'è una versione nuova all'avvio.
    pub auto_update: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self { close_to_tray: true, theme: "builtin:ruckus".into(), auto_update: true }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Settings {
        match std::fs::read_to_string(path) {
            Ok(text) => match serde_json::from_str::<Settings>(&text) {
                Ok(mut s) => {
                    s.audio.migrate();
                    s
                }
                Err(e) => {
                    // Non buttiamo via il file rotto: lo mettiamo da parte per poterlo sistemare a mano.
                    let backup = path.with_extension("rotto.json");
                    log::error!("impostazioni illeggibili ({e}), copia in {}", backup.display());
                    let _ = std::fs::copy(path, backup);
                    Settings::default()
                }
            },
            Err(_) => Settings::default(),
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?)?;
        std::fs::rename(tmp, path)
    }
}
