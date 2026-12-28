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
    /// Legge le impostazioni senza mai perdere tutto per un dettaglio:
    /// - se il file intero non si legge, recupera le sezioni sane (audio, libreria, scorciatoie, app)
    ///   e mette solo quelle rotte ai valori di partenza;
    /// - il file rotto viene copiato in `settings.rotto.json`;
    /// - ogni lettura riuscita lascia una copia in `settings.ok.json`, l'ultima versione buona.
    pub fn load(path: &Path) -> Settings {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Settings::default();
        };
        let mut s = match serde_json::from_str::<Settings>(&text) {
            Ok(s) => {
                let _ = std::fs::copy(path, path.with_extension("ok.json"));
                s
            }
            Err(e) => {
                let backup = path.with_extension("rotto.json");
                log::error!("impostazioni illeggibili ({e}), copia in {}", backup.display());
                let _ = std::fs::copy(path, backup);
                Self::salvage(&text)
            }
        };
        s.audio.migrate();
        s
    }

    /// Recupera una sezione alla volta da un file che non si legge tutto insieme.
    fn salvage(text: &str) -> Settings {
        let mut s = Settings::default();
        let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(text) else {
            return s;
        };
        fn take<T: serde::de::DeserializeOwned>(map: &serde_json::Map<String, serde_json::Value>, key: &str, into: &mut T) {
            if let Some(v) = map.get(key) {
                match serde_json::from_value::<T>(v.clone()) {
                    Ok(x) => *into = x,
                    Err(e) => log::error!("sezione «{key}» illeggibile ({e}): rimessa ai valori di partenza"),
                }
            }
        }
        take(&map, "audio", &mut s.audio);
        take(&map, "library", &mut s.library);
        take(&map, "hotkeys", &mut s.hotkeys);
        take(&map, "app", &mut s.app);
        s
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_section_does_not_wipe_the_others() {
        let mut good = Settings::default();
        good.app.theme = "builtin:dedsec".into();
        good.library.press_again_stops = true;
        let mut v = serde_json::to_value(&good).unwrap();
        v["hotkeys"] = serde_json::json!({ "profiles": "non è una lista" });
        let s = Settings::salvage(&v.to_string());
        assert_eq!(s.app.theme, "builtin:dedsec");
        assert!(s.library.press_again_stops);
        assert_eq!(s.hotkeys.active, HotkeySettings::default().active);
    }

    #[test]
    fn load_keeps_a_good_copy_and_survives_garbage() {
        let dir = std::env::temp_dir().join(format!("ruckus-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let mut s = Settings::default();
        s.app.theme = "builtin:dedsec".into();
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path).app.theme, "builtin:dedsec");
        assert!(dir.join("settings.ok.json").exists());
        std::fs::write(&path, "{ rotto").unwrap();
        assert_eq!(Settings::load(&path).app.theme, AppSettings::default().theme);
        assert!(dir.join("settings.rotto.json").exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
