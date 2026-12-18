// In release niente finestra della console su Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod settings;
mod state;
mod themes;

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use ruckus_engine::{FxKind, FxParams, FxSlot, MeterSnapshot, VoiceColor, VoicePreset, VoiceSpace, VoiceTone, VoiceVocoder};
use ruckus_hotkeys::{HotkeyEvent, Hotkeys};
use serde::Serialize;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

use crate::settings::Settings;
use crate::state::{library_changed, reload_library, AppState};

/// Argomento passato dall'avvio automatico con Windows: parte nascosto nella tray.
const MINIMIZED_ARG: &str = "--minimized";

pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

pub fn toggle_compact(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("compact") {
        if w.is_visible().unwrap_or(false) {
            let _ = w.hide();
        } else {
            let _ = w.show();
            let _ = w.set_always_on_top(true);
        }
    }
}

pub fn toggle_mic_mute(app: &AppHandle) {
    let state = app.state::<AppState>();
    let cfg = state.engine.config();
    let voices: Vec<_> = cfg.inputs.iter().filter(|s| s.voice).collect();
    let mute = !voices.first().map(|s| s.mute).unwrap_or(false);
    for s in voices {
        state.engine.set_strip_mute(&s.id, mute);
    }
    state.mark_dirty();
    let _ = app.emit("settings", state.full_settings());
}

/// Manda (o smette di mandare) il microfono, con i suoi effetti, anche alle cuffie:
/// serve a sentirsi mentre si gioca per controllare quali effetti sono accesi.
pub fn toggle_mic_monitor(app: &AppHandle) {
    let state = app.state::<AppState>();
    let cfg = state.engine.config();
    let voices: Vec<_> = cfg.inputs.iter().filter(|s| s.voice).collect();
    let listen = !voices.first().map(|s| s.routes.monitor).unwrap_or(false);
    for s in voices {
        state.engine.set_strip_routes(&s.id, ruckus_engine::Routes { monitor: listen, ..s.routes });
    }
    log::info!("ascolto del microfono in cuffia: {}", if listen { "acceso" } else { "spento" });
    state.mark_dirty();
    let _ = app.emit("settings", state.full_settings());
}

fn next_profile(app: &AppHandle) {
    let state = app.state::<AppState>();
    {
        let mut s = state.settings.lock();
        let ps = &s.hotkeys.profiles;
        if ps.is_empty() {
            return;
        }
        let i = ps.iter().position(|p| p.id == s.hotkeys.active).unwrap_or(0);
        s.hotkeys.active = ps[(i + 1) % ps.len()].id.clone();
    }
    state.apply_hotkeys();
    state.mark_dirty();
    let _ = app.emit("settings", state.full_settings());
}

/// Scorciatoie della voce. `action` è `off` oppure `<gruppo>:<valore>` (es. `tone:autotune`,
/// `vocoder:tetris`, `color:radio`, `space:eco`). Ripremere un effetto già acceso lo toglie.
/// Vale per i canali microfono.
fn voice_action(app: &AppHandle, action: &str) {
    fn parse<T: serde::de::DeserializeOwned>(v: &str) -> Option<T> {
        serde_json::from_value(serde_json::Value::String(v.into())).ok()
    }
    let state = app.state::<AppState>();
    let cfg = state.engine.config();
    for s in cfg.inputs.iter().filter(|s| s.voice) {
        let Some((i, slot)) = s.chain.iter().enumerate().find(|(_, f)| f.params.kind() == FxKind::Voice) else { continue };
        let FxParams::Voice { mut tone, mut vocoder, mut color, mut space, mix, pitch, .. } = slot.params else { continue };
        let on = slot.on;
        match action.split_once(':') {
            None if action == "off" => {
                (tone, vocoder, color, space) = Default::default();
            }
            Some(("tone", v)) => {
                if let Some(t) = parse::<VoiceTone>(v) {
                    tone = if on && tone == t { VoiceTone::Normale } else { t };
                }
            }
            Some(("vocoder", v)) => {
                if let Some(t) = parse::<VoiceVocoder>(v) {
                    vocoder = if on && vocoder == t { VoiceVocoder::Nessuno } else { t };
                }
            }
            Some(("color", v)) => {
                if let Some(t) = parse::<VoiceColor>(v) {
                    color = if on && color == t { VoiceColor::Nessuno } else { t };
                }
            }
            Some(("space", v)) => {
                if let Some(t) = parse::<VoiceSpace>(v) {
                    space = if on && space == t { VoiceSpace::Nessuno } else { t };
                }
            }
            _ => {
                // Scorciatoie salvate con la prima versione (un preset solo).
                if let Some(p) = parse::<VoicePreset>(action) {
                    let v = p.to_settings();
                    (tone, vocoder, color, space) = (v.tone, v.vocoder, v.color, v.space);
                }
            }
        }
        let any = tone != VoiceTone::Normale || vocoder != VoiceVocoder::Nessuno || color != VoiceColor::Nessuno || space != VoiceSpace::Nessuno;
        let params = FxParams::Voice { tone, vocoder, color, space, mix, pitch, preset: None };
        state.engine.set_strip_fx(&s.id, i, FxSlot::new(any, params));
    }
    state.mark_dirty();
    let _ = app.emit("settings", state.full_settings());
}

fn run_action(app: &AppHandle, action: &str) {
    let state = app.state::<AppState>();
    match action {
        "stop_all" => state.engine.stop_all(),
        "mute_mic" => toggle_mic_mute(app),
        "listen_mic" => toggle_mic_monitor(app),
        "toggle_compact" => toggle_compact(app),
        "next_profile" => next_profile(app),
        "show_window" => show_main(app),
        a => {
            if let Some(id) = a.strip_prefix("sound:") {
                state.play(id);
            } else if let Some(rest) = a.strip_prefix("voice:") {
                voice_action(app, rest);
            }
        }
    }
}

fn on_hotkey(app: &AppHandle, ev: HotkeyEvent) {
    if !matches!(ev, HotkeyEvent::Key { .. }) {
        log::info!("scorciatoie: {ev:?}");
    }
    match &ev {
        HotkeyEvent::Pressed { action } => run_action(app, action),
        HotkeyEvent::Released { action } => {
            if let Some(id) = action.strip_prefix("sound:") {
                app.state::<AppState>().release(id);
            }
        }
        _ => {}
    }
    let _ = app.emit("hotkey", ev);
}

#[derive(Serialize, Clone)]
struct PlayingSound {
    id: String,
    progress: f32,
}

#[derive(Serialize, Clone)]
struct MetersPayload {
    #[serde(flatten)]
    snap: MeterSnapshot,
    sounds: Vec<PlayingSound>,
}

/// Thread che manda i meter alla UI (~30 al secondo), salva le impostazioni e controlla la cartella dei suoni.
fn background(app: AppHandle) {
    std::thread::Builder::new()
        .name("ruckus ui".into())
        .spawn(move || {
            let state = app.state::<AppState>();
            let mut last_status = String::new();
            let mut last_slow = Instant::now();
            let mut tick = 0u32;
            let mut visible = true;
            loop {
                std::thread::sleep(Duration::from_millis(33));
                tick = tick.wrapping_add(1);
                // Con tutte le finestre nascoste (in gioco) non serve aggiornare i meter.
                if tick.is_multiple_of(15) {
                    visible = ["main", "compact"].iter().any(|l| app.get_webview_window(l).and_then(|w| w.is_visible().ok()).unwrap_or(false));
                }
                let snap = if visible { state.engine.meters() } else { Default::default() };
                let sounds = {
                    let map = state.key_to_id.read();
                    snap.playing.iter().filter_map(|(k, p)| map.get(k).map(|id| PlayingSound { id: id.clone(), progress: *p })).collect()
                };
                if visible {
                    let _ = app.emit("meters", MetersPayload { snap, sounds });
                }

                if last_slow.elapsed() > Duration::from_secs(2) {
                    last_slow = Instant::now();
                    let st = state.engine.status();
                    let js = serde_json::to_string(&st).unwrap_or_default();
                    if js != last_status {
                        last_status = js;
                        let _ = app.emit("status", st);
                    }
                    state.save_if_dirty();
                    if !state.library_loading.load(Ordering::Relaxed) && library_changed(&state) {
                        reload_library(&app);
                    }
                }
            }
        })
        .expect("thread ui");
}

fn tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Apri Ruckus", true, None::<&str>)?;
    let compact = MenuItem::with_id(app, "compact", "Vista compatta", true, None::<&str>)?;
    let mute = MenuItem::with_id(app, "mute", "Mute microfono", true, None::<&str>)?;
    let listen = MenuItem::with_id(app, "listen", "Ascoltati in cuffia", true, None::<&str>)?;
    let stop = MenuItem::with_id(app, "stop", "Ferma tutti i suoni", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Esci", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &compact, &mute, &listen, &stop, &sep, &quit])?;
    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("Ruckus")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, ev| match ev.id().as_ref() {
            "open" => show_main(app),
            "compact" => toggle_compact(app),
            "mute" => toggle_mic_mute(app),
            "listen" => toggle_mic_monitor(app),
            "stop" => app.state::<AppState>().engine.stop_all(),
            "quit" => {
                app.state::<AppState>().mark_dirty();
                app.state::<AppState>().save_if_dirty();
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

/// Identificatore dell'app (uguale a `identifier` in tauri.conf.json): dà il nome alla cartella dei dati.
const APP_ID: &str = "io.github.ruckus-mixer";

/// Stessa cartella di `app.path().app_config_dir()`, ma calcolata prima che Tauri parta:
/// lo stato deve esistere prima che la finestra possa chiamare un comando.
fn config_dir() -> std::path::PathBuf {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(std::path::PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))
    };
    base.unwrap_or_else(std::env::temp_dir).join(APP_ID)
}

fn main() {
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("info,symphonia=error,symphonia_core=error,symphonia_bundle_mp3=error"),
    )
    .init();
    let start_minimized = std::env::args().any(|a| a == MINIMIZED_ARG);
    let path = config_dir().join("settings.json");
    log::info!("impostazioni in {}", path.display());
    let state = AppState::new(Settings::load(&path), path);

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec![MINIMIZED_ARG])))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        // Lo stato va registrato qui e non in `setup`: la finestra può già chiamare comandi
        // prima che `setup` finisca (succede nella versione installata, che carica più in fretta).
        .manage(state)
        .setup(move |app| {
            {
                let state = app.state::<AppState>();
                let mut s = state.settings.lock();
                if s.library.root.is_none() {
                    // Prima volta: una cartella "Ruckus Soundboard" dentro Musica.
                    let base = app.path().audio_dir().or_else(|_| app.path().home_dir())?;
                    s.library.root = Some(base.join("Ruckus Soundboard"));
                }
            }

            let handle = app.handle().clone();
            let hk = Hotkeys::start(move |ev| on_hotkey(&handle, ev));
            let state = app.state::<AppState>();
            let _ = state.hotkeys.set(hk);
            state.apply_hotkeys();
            state.mark_dirty(); // salva subito, così il file esiste e si vede dove sta

            tray(app.handle())?;
            reload_library(app.handle());
            background(app.handle().clone());
            if !start_minimized {
                show_main(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                let state = app.state::<AppState>();
                if window.label() == "compact" || state.settings.lock().app.close_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                } else {
                    state.mark_dirty();
                    state.save_if_dirty();
                    app.exit(0);
                }
            }
        })
        .invoke_handler(commands::handler())
        .run(tauri::generate_context!())
        .expect("errore all'avvio di Ruckus");
}
