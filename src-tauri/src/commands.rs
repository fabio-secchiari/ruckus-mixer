//! Comandi chiamati dalla UI con `invoke(...)`.

use std::path::PathBuf;

use ruckus_engine::{
    list_audio_apps, list_devices, AppInfo, BusId, DeviceList, EngineStatus, FxParams, FxSlot, InputSource, InputStrip, PlayMode, Routes, SoundInfo,
};
use ruckus_hotkeys::HotkeyOptions;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_autostart::ManagerExt;

use crate::settings::{Profile, Settings, SoundSettings};
use crate::state::{reload_library, AppState, LibraryPayload};

type R<T> = Result<T, String>;

#[derive(Serialize)]
pub struct Snapshot {
    settings: Settings,
    devices: DeviceList,
    status: EngineStatus,
    library: LibraryPayload,
    hotkeys_global: bool,
    /// Cosa fare se le scorciatoie globali non funzionano (es. permessi su Linux).
    hotkeys_note: Option<String>,
    /// Si può impedire che il tasto di una scorciatoia arrivi al gioco (solo Windows).
    hotkeys_can_block: bool,
    /// `windows`, `linux` o `macos`.
    platform: &'static str,
    /// Aggiornamento automatico configurato (chiave pubblica presente in tauri.conf.json).
    updater: bool,
    autostart: bool,
    version: &'static str,
}

#[tauri::command]
pub fn get_snapshot(app: AppHandle, state: State<'_, AppState>) -> Snapshot {
    Snapshot {
        settings: state.full_settings(),
        devices: list_devices(),
        status: state.engine.status(),
        library: state.library_payload(),
        hotkeys_global: state.hotkeys.get().map(|h| h.is_global()).unwrap_or(false),
        hotkeys_note: state.hotkeys.get().and_then(|h| h.note()),
        hotkeys_can_block: state.hotkeys.get().map(|h| h.can_block()).unwrap_or(false),
        platform: std::env::consts::OS,
        updater: updater_configured(&app),
        autostart: app.autolaunch().is_enabled().unwrap_or(false),
        version: env!("CARGO_PKG_VERSION"),
    }
}

fn updater_configured(app: &AppHandle) -> bool {
    // Su Linux funziona solo per l'AppImage; in sviluppo non ha senso.
    let supported = cfg!(windows) || std::env::var_os("APPIMAGE").is_some();
    let has_key = app.config().plugins.0.get("updater").and_then(|u| u.get("pubkey")).and_then(|k| k.as_str()).is_some_and(|k| !k.trim().is_empty());
    supported && has_key && !cfg!(debug_assertions)
}

#[tauri::command]
pub fn get_devices() -> DeviceList {
    list_devices()
}

#[tauri::command]
pub fn get_status(state: State<'_, AppState>) -> EngineStatus {
    state.engine.status()
}

#[tauri::command]
pub fn get_apps() -> Vec<AppInfo> {
    list_audio_apps()
}

// --- Canali ---------------------------------------------------------------

#[tauri::command]
pub fn set_strip_gain(state: State<'_, AppState>, id: String, gain_db: f32) {
    state.engine.set_strip_gain(&id, gain_db);
    state.mark_dirty();
}

#[tauri::command]
pub fn set_strip_mute(state: State<'_, AppState>, id: String, mute: bool) {
    state.engine.set_strip_mute(&id, mute);
    state.mark_dirty();
}

#[tauri::command]
pub fn set_strip_routes(state: State<'_, AppState>, id: String, routes: Routes) {
    state.engine.set_strip_routes(&id, routes);
    state.mark_dirty();
}

#[tauri::command]
pub fn set_strip_send(state: State<'_, AppState>, id: String, bus: BusId, db: f32) {
    state.engine.set_strip_send(&id, bus, db);
    state.mark_dirty();
}

#[tauri::command]
pub fn set_strip_fx(state: State<'_, AppState>, id: String, slot: usize, fx: FxSlot) -> R<()> {
    if !state.engine.set_strip_fx(&id, slot, fx) {
        return Err("effetto non trovato".into());
    }
    state.mark_dirty();
    Ok(())
}

/// Cambia da dove arriva l'audio di un canale (riavvia i dispositivi).
#[tauri::command]
pub fn set_strip_source(state: State<'_, AppState>, id: String, source: InputSource) -> R<()> {
    let mut cfg = state.engine.config();
    let strip = cfg.inputs.iter_mut().find(|s| s.id == id).ok_or("canale non trovato")?;
    if strip.source == InputSource::Soundboard || source == InputSource::Soundboard {
        return Err("la soundboard ha un canale fisso".into());
    }
    strip.source = source;
    state.engine.reconfigure(cfg);
    state.mark_dirty();
    Ok(())
}

#[tauri::command]
pub fn rename_strip(state: State<'_, AppState>, id: String, name: String) -> R<()> {
    let mut cfg = state.engine.config();
    let name = name.trim();
    if name.is_empty() {
        return Err("il nome non può essere vuoto".into());
    }
    cfg.inputs.iter_mut().find(|s| s.id == id).ok_or("canale non trovato")?.name = name.chars().take(24).collect();
    state.engine.reconfigure(cfg);
    state.mark_dirty();
    Ok(())
}

/// Aggiunge un canale: `kind` è `device`, `app` o `loopback`.
#[tauri::command]
pub fn add_input(state: State<'_, AppState>, kind: String) -> R<String> {
    let mut cfg = state.engine.config();
    if cfg.inputs.len() >= 8 {
        return Err("massimo 8 ingressi".into());
    }
    let n = (1..).find(|i| !cfg.inputs.iter().any(|s| s.id == format!("in{i}"))).unwrap_or(99);
    let id = format!("in{n}");
    let (name, source, voice, chain) = match kind.as_str() {
        "device" => (
            "Microfono 2",
            InputSource::Device { device: None },
            true,
            vec![
                FxSlot::new(false, FxParams::Denoise { mode: ruckus_engine::DenoiseMode::Light }),
                FxSlot::new(false, FxParams::Gate { threshold_db: -42.0, release_ms: 120.0 }),
                ruckus_engine::config::voice_off(),
                ruckus_engine::config::eq_flat(),
                FxSlot::new(false, FxParams::Compressor { amount: 35.0 }),
            ],
        ),
        "app" => (
            "App",
            InputSource::App { exe: None },
            false,
            vec![ruckus_engine::config::voice_off(), FxSlot::new(false, FxParams::Ducking { depth_db: -12.0 }), ruckus_engine::config::eq_flat()],
        ),
        "loopback" => (
            "Audio di sistema",
            InputSource::Loopback { device: None },
            false,
            vec![ruckus_engine::config::voice_off(), FxSlot::new(false, FxParams::Ducking { depth_db: -12.0 }), ruckus_engine::config::eq_flat()],
        ),
        _ => return Err("tipo di ingresso sconosciuto".into()),
    };
    let strip = InputStrip {
        id: id.clone(),
        name: name.into(),
        source,
        gain_db: 0.0,
        mute: false,
        voice,
        routes: Routes { monitor: false, virtual_mic: true },
        sends: Default::default(),
        chain,
    };
    // I nuovi canali vanno prima della soundboard, che resta sempre in fondo.
    let pos = cfg.inputs.iter().position(|s| s.source == InputSource::Soundboard).unwrap_or(cfg.inputs.len());
    cfg.inputs.insert(pos, strip);
    state.engine.reconfigure(cfg);
    state.mark_dirty();
    Ok(id)
}

#[tauri::command]
pub fn remove_input(state: State<'_, AppState>, id: String) -> R<()> {
    let mut cfg = state.engine.config();
    let pos = cfg.inputs.iter().position(|s| s.id == id).ok_or("canale non trovato")?;
    if cfg.inputs[pos].source == InputSource::Soundboard {
        return Err("il canale della soundboard non si può togliere".into());
    }
    cfg.inputs.remove(pos);
    state.engine.reconfigure(cfg);
    state.mark_dirty();
    Ok(())
}

// --- Uscite ---------------------------------------------------------------

#[tauri::command]
pub fn set_bus_gain(state: State<'_, AppState>, bus: BusId, gain_db: f32) {
    state.engine.set_bus_gain(bus, gain_db);
    state.mark_dirty();
}

#[tauri::command]
pub fn set_bus_mute(state: State<'_, AppState>, bus: BusId, mute: bool) {
    state.engine.set_bus_mute(bus, mute);
    state.mark_dirty();
}

#[tauri::command]
pub fn set_bus_fx(state: State<'_, AppState>, bus: BusId, slot: usize, fx: FxSlot) -> R<()> {
    if !state.engine.set_bus_fx(bus, slot, fx) {
        return Err("effetto non trovato".into());
    }
    state.mark_dirty();
    Ok(())
}

#[tauri::command]
pub fn set_bus_device(state: State<'_, AppState>, bus: BusId, device: Option<String>) {
    let mut cfg = state.engine.config();
    cfg.bus_mut(bus).device = device;
    state.engine.reconfigure(cfg);
    state.mark_dirty();
}

#[tauri::command]
pub fn set_latency(state: State<'_, AppState>, ms: u32) {
    let mut cfg = state.engine.config();
    cfg.latency_ms = ms.clamp(5, 100);
    state.engine.reconfigure(cfg);
    state.mark_dirty();
}

#[tauri::command]
pub fn set_exclusive_virtual_mic(state: State<'_, AppState>, on: bool) {
    let mut cfg = state.engine.config();
    cfg.exclusive_virtual_mic = on;
    state.engine.reconfigure(cfg);
    state.mark_dirty();
}

#[tauri::command]
pub fn restart_audio(state: State<'_, AppState>) {
    state.engine.restart();
}

// --- Soundboard -----------------------------------------------------------

#[tauri::command]
pub fn get_library(state: State<'_, AppState>) -> LibraryPayload {
    state.library_payload()
}

#[tauri::command]
pub fn set_library_root(app: AppHandle, state: State<'_, AppState>, root: PathBuf) {
    state.settings.lock().library.root = Some(root);
    state.mark_dirty();
    reload_library(&app);
}

#[tauri::command]
pub fn rescan_library(app: AppHandle) {
    reload_library(&app);
}

#[tauri::command]
pub fn open_library_folder(app: AppHandle, state: State<'_, AppState>) -> R<()> {
    use tauri_plugin_opener::OpenerExt;
    let root = state.settings.lock().library.root.clone().ok_or("nessuna cartella scelta")?;
    let _ = std::fs::create_dir_all(&root);
    app.opener().open_path(root.display().to_string(), None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn play_sound(state: State<'_, AppState>, id: String) {
    state.play(&id);
}

#[tauri::command]
pub fn release_sound(state: State<'_, AppState>, id: String) {
    state.release(&id);
}

#[tauri::command]
pub fn stop_all(state: State<'_, AppState>) {
    state.engine.stop_all();
}

#[tauri::command]
pub fn set_sound_settings(state: State<'_, AppState>, id: String, volume_db: f32, mode: PlayMode) {
    state.settings.lock().library.sounds.insert(id, SoundSettings { volume_db: volume_db.clamp(-30.0, 12.0), mode });
    state.mark_dirty();
}

#[tauri::command]
pub fn set_press_again_stops(state: State<'_, AppState>, value: bool) {
    state.settings.lock().library.press_again_stops = value;
    state.mark_dirty();
}

// --- Scorciatoie ----------------------------------------------------------

fn hotkeys_changed(app: &AppHandle, state: &AppState) {
    state.apply_hotkeys();
    state.mark_dirty();
    let _ = app.emit("settings", state.full_settings());
}

/// Assegna (o toglie, con `keys: null`) una scorciatoia nel profilo attivo.
/// Se la combinazione era già usata da un'altra azione, la toglie lì e ritorna il nome di quell'azione.
#[tauri::command]
pub fn set_binding(app: AppHandle, state: State<'_, AppState>, action: String, keys: Option<Vec<String>>) -> Option<String> {
    let mut freed = None;
    {
        let mut s = state.settings.lock();
        let p = s.hotkeys.active_profile_mut()?;
        match keys {
            Some(keys) if !keys.is_empty() => {
                let same = |a: &Vec<String>| a.len() == keys.len() && a.iter().all(|k| keys.contains(k));
                if let Some(other) = p.bindings.iter().find(|(a, k)| **a != action && same(k)).map(|(a, _)| a.clone()) {
                    p.bindings.remove(&other);
                    freed = Some(other);
                }
                p.bindings.insert(action, keys);
            }
            _ => {
                p.bindings.remove(&action);
            }
        }
    }
    hotkeys_changed(&app, &state);
    freed
}

#[tauri::command]
pub fn set_active_profile(app: AppHandle, state: State<'_, AppState>, id: String) {
    state.settings.lock().hotkeys.active = id;
    hotkeys_changed(&app, &state);
}

#[tauri::command]
pub fn add_profile(app: AppHandle, state: State<'_, AppState>, name: String, copy_active: bool) -> String {
    let id = {
        let mut s = state.settings.lock();
        let n = (1..).find(|i| !s.hotkeys.profiles.iter().any(|p| p.id == format!("profilo{i}"))).unwrap_or(99);
        let id = format!("profilo{n}");
        let bindings = if copy_active { s.hotkeys.active_profile().map(|p| p.bindings.clone()).unwrap_or_default() } else { Default::default() };
        let name = if name.trim().is_empty() { format!("Profilo {n}") } else { name.trim().chars().take(32).collect() };
        s.hotkeys.profiles.push(Profile { id: id.clone(), name, bindings });
        s.hotkeys.active = id.clone();
        id
    };
    hotkeys_changed(&app, &state);
    id
}

#[tauri::command]
pub fn rename_profile(app: AppHandle, state: State<'_, AppState>, id: String, name: String) {
    if let Some(p) = state.settings.lock().hotkeys.profiles.iter_mut().find(|p| p.id == id) {
        if !name.trim().is_empty() {
            p.name = name.trim().chars().take(32).collect();
        }
    }
    hotkeys_changed(&app, &state);
}

#[tauri::command]
pub fn delete_profile(app: AppHandle, state: State<'_, AppState>, id: String) -> R<()> {
    {
        let mut s = state.settings.lock();
        if s.hotkeys.profiles.len() <= 1 {
            return Err("serve almeno un profilo".into());
        }
        s.hotkeys.profiles.retain(|p| p.id != id);
        if s.hotkeys.active == id {
            s.hotkeys.active = s.hotkeys.profiles[0].id.clone();
        }
    }
    hotkeys_changed(&app, &state);
    Ok(())
}

#[tauri::command]
pub fn set_hotkey_options(app: AppHandle, state: State<'_, AppState>, options: HotkeyOptions) {
    state.settings.lock().hotkeys.options = options;
    hotkeys_changed(&app, &state);
}

#[tauri::command]
pub fn start_recording(state: State<'_, AppState>) -> bool {
    log::info!("registrazione scorciatoia avviata");
    match state.hotkeys.get() {
        Some(h) if h.is_global() => {
            h.start_recording();
            true
        }
        // Senza hook globale (sviluppo su Linux) registra la UI con gli eventi del browser.
        _ => false,
    }
}

#[tauri::command]
pub fn set_key_monitor(state: State<'_, AppState>, on: bool) {
    if let Some(h) = state.hotkeys.get() {
        h.set_monitor(on);
    }
}

#[tauri::command]
pub fn cancel_recording(state: State<'_, AppState>) {
    if let Some(h) = state.hotkeys.get() {
        h.cancel_recording();
    }
}

/// Assegna Ctrl destro + tastierino ai suoni di una categoria che non hanno ancora una scorciatoia.
#[tauri::command]
pub fn auto_assign(app: AppHandle, state: State<'_, AppState>, category: String) -> usize {
    const PAD: [&str; 12] = [
        "Numpad1",
        "Numpad2",
        "Numpad3",
        "Numpad4",
        "Numpad5",
        "Numpad6",
        "Numpad7",
        "Numpad8",
        "Numpad9",
        "NumpadDivide",
        "NumpadMultiply",
        "NumpadSubtract",
    ];
    let sounds: Vec<SoundInfo> = state.library.read().sounds().iter().filter(|s| s.category == category).cloned().collect();
    let mut assigned = 0;
    {
        let mut s = state.settings.lock();
        let Some(p) = s.hotkeys.active_profile_mut() else { return 0 };
        let used: Vec<Vec<String>> = p.bindings.values().cloned().collect();
        let mut free = PAD.iter().map(|k| vec!["ControlRight".to_string(), k.to_string()]).filter(|c| !used.contains(c));
        for snd in sounds {
            let action = format!("sound:{}", snd.id);
            if p.bindings.contains_key(&action) {
                continue;
            }
            let Some(combo) = free.next() else { break };
            p.bindings.insert(action, combo);
            assigned += 1;
        }
    }
    hotkeys_changed(&app, &state);
    assigned
}

// --- Temi -----------------------------------------------------------------

#[tauri::command]
pub fn list_themes(app: AppHandle) -> R<Vec<crate::themes::ThemeFile>> {
    crate::themes::list(&app)
}

#[tauri::command]
pub fn import_theme(app: AppHandle, path: PathBuf) -> R<String> {
    crate::themes::import(&app, &path)
}

#[tauri::command]
pub fn save_theme(app: AppHandle, name: String, content: String) -> R<String> {
    crate::themes::save(&app, &name, &content)
}

#[tauri::command]
pub fn delete_theme(app: AppHandle, file: String) -> R<()> {
    crate::themes::delete(&app, &file)
}

#[tauri::command]
pub fn open_themes_folder(app: AppHandle) -> R<()> {
    use tauri_plugin_opener::OpenerExt;
    let d = crate::themes::dir(&app)?;
    app.opener().open_path(d.display().to_string(), None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_theme(app: AppHandle, state: State<'_, AppState>, id: String) {
    state.settings.lock().app.theme = id;
    state.mark_dirty();
    let _ = app.emit("settings", state.full_settings());
}

// --- App ------------------------------------------------------------------

#[tauri::command]
pub fn set_autostart(app: AppHandle, enabled: bool) -> R<bool> {
    let al = app.autolaunch();
    if enabled { al.enable() } else { al.disable() }.map_err(|e| e.to_string())?;
    al.is_enabled().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_auto_update(state: State<'_, AppState>, value: bool) {
    state.settings.lock().app.auto_update = value;
    state.mark_dirty();
}

#[tauri::command]
pub fn set_close_to_tray(state: State<'_, AppState>, value: bool) {
    state.settings.lock().app.close_to_tray = value;
    state.mark_dirty();
}

#[tauri::command]
pub fn toggle_compact(app: AppHandle) {
    crate::toggle_compact(&app);
}

#[tauri::command]
pub fn show_main(app: AppHandle) {
    crate::show_main(&app);
}

#[tauri::command]
pub fn toggle_mic_monitor(app: AppHandle) {
    crate::toggle_mic_monitor(&app);
}

#[tauri::command]
pub fn toggle_mic_mute(app: AppHandle) {
    crate::toggle_mic_mute(&app);
}

pub fn handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        get_snapshot,
        get_devices,
        get_status,
        get_apps,
        set_strip_gain,
        set_strip_mute,
        set_strip_routes,
        set_strip_send,
        set_strip_fx,
        set_strip_source,
        rename_strip,
        add_input,
        remove_input,
        set_bus_gain,
        set_bus_mute,
        set_bus_fx,
        set_bus_device,
        set_latency,
        set_exclusive_virtual_mic,
        restart_audio,
        get_library,
        set_library_root,
        rescan_library,
        open_library_folder,
        play_sound,
        release_sound,
        stop_all,
        set_sound_settings,
        set_press_again_stops,
        set_binding,
        set_active_profile,
        add_profile,
        rename_profile,
        delete_profile,
        set_hotkey_options,
        start_recording,
        cancel_recording,
        set_key_monitor,
        auto_assign,
        list_themes,
        import_theme,
        save_theme,
        delete_theme,
        open_themes_folder,
        set_theme,
        set_autostart,
        set_close_to_tray,
        set_auto_update,
        toggle_compact,
        show_main,
        toggle_mic_mute,
        toggle_mic_monitor,
    ]
}
