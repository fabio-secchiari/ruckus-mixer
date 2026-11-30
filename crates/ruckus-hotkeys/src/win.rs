//! Hook di tastiera a basso livello (Windows).

use std::sync::Arc;
use std::time::Instant;

use parking_lot::RwLock;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, PostThreadMessageW, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, HC_ACTION,
    KBDLLHOOKSTRUCT, LLKHF_EXTENDED, LLKHF_UP, MSG, WH_KEYBOARD_LL, WM_QUIT,
};

use crate::Shared;

static SHARED: RwLock<Option<Arc<Shared>>> = RwLock::new(None);

pub struct HookThread {
    thread_id: u32,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl HookThread {
    pub fn start(shared: Arc<Shared>) -> Result<Self, String> {
        *SHARED.write() = Some(shared);
        let (tx, rx) = std::sync::mpsc::channel::<Result<u32, String>>();
        let handle = std::thread::Builder::new()
            .name("ruckus hook tastiera".into())
            .spawn(move || unsafe {
                let module = GetModuleHandleW(None).ok();
                let hook = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), module.map(Into::into), 0) {
                    Ok(h) => h,
                    Err(e) => {
                        let _ = tx.send(Err(e.to_string()));
                        return;
                    }
                };
                log::info!("hook di tastiera installato");
                let _ = tx.send(Ok(GetCurrentThreadId()));
                // L'hook viene chiamato dentro questo ciclo di messaggi.
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                let _ = UnhookWindowsHookEx(hook);
            })
            .map_err(|e| e.to_string())?;
        let thread_id = rx.recv().map_err(|e| e.to_string())??;
        Ok(Self { thread_id, handle: Some(handle) })
    }
}

impl Drop for HookThread {
    fn drop(&mut self) {
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        *SHARED.write() = None;
    }
}

const WM_KEYDOWN: usize = 0x0100;
const WM_SYSKEYDOWN: usize = 0x0104;

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        let down = matches!(wparam.0, WM_KEYDOWN | WM_SYSKEYDOWN) && (kb.flags.0 & LLKHF_UP.0) == 0;
        let extended = (kb.flags.0 & LLKHF_EXTENDED.0) != 0;
        // AltGr manda un Ctrl sinistro finto con scan code 0x21D: lo ignoriamo.
        let fake_ctrl = kb.vkCode == 0xA2 && kb.scanCode == 0x21D;
        if !fake_ctrl {
            if let Some(name) = code_name(kb.vkCode, kb.scanCode, extended) {
                if let Some(shared) = SHARED.read().clone() {
                    if shared.seen.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3 {
                        log::info!("hook: ricevuto {name} ({})", if down { "giù" } else { "su" });
                    }
                    if shared.monitor.load(std::sync::atomic::Ordering::Relaxed) {
                        let _ = shared.tx.send(crate::HotkeyEvent::Key { code: name.to_string(), down });
                    }
                    let now = Instant::now();
                    let outcome = {
                        let mut m = shared.matcher.lock();
                        if down {
                            // Se un rilascio si è perso (es. dopo Ctrl+Alt+Canc) togliamo i modificatori
                            // che Windows dà per rilasciati, ma solo se premuti da più di 2 secondi:
                            // appena premuti lo stato asincrono può non essere ancora aggiornato.
                            m.prune_stale(std::time::Duration::from_secs(2), now, is_physically_down);
                            m.key_down(name, now)
                        } else {
                            m.key_up(name, now)
                        }
                    };
                    for ev in outcome.events {
                        let _ = shared.tx.send(ev);
                    }
                    if outcome.swallow {
                        return LRESULT(1);
                    }
                }
            }
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

/// Serve solo per i modificatori: verifica che siano davvero premuti.
fn is_physically_down(code: &str) -> bool {
    let vk = match code {
        "ControlLeft" => 0xA2,
        "ControlRight" => 0xA3,
        "AltLeft" => 0xA4,
        "AltRight" => 0xA5,
        "ShiftLeft" => 0xA0,
        "ShiftRight" => 0xA1,
        "MetaLeft" => 0x5B,
        "MetaRight" => 0x5C,
        _ => return true,
    };
    unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
}

/// Nome `KeyboardEvent.code` da codice virtuale, scan code e flag "esteso".
fn code_name(vk: u32, scan: u32, ext: bool) -> Option<&'static str> {
    const DIGITS: [&str; 10] = ["Digit0", "Digit1", "Digit2", "Digit3", "Digit4", "Digit5", "Digit6", "Digit7", "Digit8", "Digit9"];
    const NUMPAD: [&str; 10] = ["Numpad0", "Numpad1", "Numpad2", "Numpad3", "Numpad4", "Numpad5", "Numpad6", "Numpad7", "Numpad8", "Numpad9"];
    const LETTERS: [&str; 26] = [
        "KeyA", "KeyB", "KeyC", "KeyD", "KeyE", "KeyF", "KeyG", "KeyH", "KeyI", "KeyJ", "KeyK", "KeyL", "KeyM", "KeyN", "KeyO", "KeyP", "KeyQ",
        "KeyR", "KeyS", "KeyT", "KeyU", "KeyV", "KeyW", "KeyX", "KeyY", "KeyZ",
    ];
    const FKEYS: [&str; 24] = [
        "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12", "F13", "F14", "F15", "F16", "F17", "F18", "F19", "F20", "F21",
        "F22", "F23", "F24",
    ];
    Some(match vk {
        0x30..=0x39 => DIGITS[(vk - 0x30) as usize],
        0x41..=0x5A => LETTERS[(vk - 0x41) as usize],
        0x60..=0x69 => NUMPAD[(vk - 0x60) as usize],
        0x70..=0x87 => FKEYS[(vk - 0x70) as usize],
        // Alcune tastiere/driver mandano i codici generici: destra/sinistra si capisce da scan code e flag.
        0x10 => {
            if scan == 0x36 {
                "ShiftRight"
            } else {
                "ShiftLeft"
            }
        }
        0x11 => {
            if ext {
                "ControlRight"
            } else {
                "ControlLeft"
            }
        }
        0x12 => {
            if ext {
                "AltRight"
            } else {
                "AltLeft"
            }
        }
        0xA0 => "ShiftLeft",
        0xA1 => "ShiftRight",
        0xA2 => "ControlLeft",
        0xA3 => "ControlRight",
        0xA4 => "AltLeft",
        0xA5 => "AltRight",
        0x5B => "MetaLeft",
        0x5C => "MetaRight",
        0x5D => "ContextMenu",
        0x6A => "NumpadMultiply",
        0x6B => "NumpadAdd",
        0x6C => "NumpadComma",
        0x6D => "NumpadSubtract",
        0x6E => "NumpadDecimal",
        0x6F => "NumpadDivide",
        0x0D => {
            if ext {
                "NumpadEnter"
            } else {
                "Enter"
            }
        }
        // Con NumLock spento il tastierino manda i tasti di navigazione senza flag "esteso".
        0x2D => {
            if ext {
                "Insert"
            } else {
                "Numpad0"
            }
        }
        0x23 => {
            if ext {
                "End"
            } else {
                "Numpad1"
            }
        }
        0x28 => {
            if ext {
                "ArrowDown"
            } else {
                "Numpad2"
            }
        }
        0x22 => {
            if ext {
                "PageDown"
            } else {
                "Numpad3"
            }
        }
        0x25 => {
            if ext {
                "ArrowLeft"
            } else {
                "Numpad4"
            }
        }
        0x0C => "Numpad5",
        0x27 => {
            if ext {
                "ArrowRight"
            } else {
                "Numpad6"
            }
        }
        0x24 => {
            if ext {
                "Home"
            } else {
                "Numpad7"
            }
        }
        0x26 => {
            if ext {
                "ArrowUp"
            } else {
                "Numpad8"
            }
        }
        0x21 => {
            if ext {
                "PageUp"
            } else {
                "Numpad9"
            }
        }
        0x2E => {
            if ext {
                "Delete"
            } else {
                "NumpadDecimal"
            }
        }
        0x08 => "Backspace",
        0x09 => "Tab",
        0x13 => "Pause",
        0x14 => "CapsLock",
        0x1B => "Escape",
        0x20 => "Space",
        0x2C => "PrintScreen",
        0x90 => "NumLock",
        0x91 => "ScrollLock",
        0xAD => "AudioVolumeMute",
        0xAE => "AudioVolumeDown",
        0xAF => "AudioVolumeUp",
        0xB0 => "MediaTrackNext",
        0xB1 => "MediaTrackPrevious",
        0xB2 => "MediaStop",
        0xB3 => "MediaPlayPause",
        // Punteggiatura: dipende dal layout, quindi usiamo la posizione fisica (scan code).
        _ => match scan {
            0x29 => "Backquote",
            0x0C => "Minus",
            0x0D => "Equal",
            0x1A => "BracketLeft",
            0x1B => "BracketRight",
            0x2B => "Backslash",
            0x27 => "Semicolon",
            0x28 => "Quote",
            0x33 => "Comma",
            0x34 => "Period",
            0x35 => "Slash",
            0x56 => "IntlBackslash",
            _ => return None,
        },
    })
}
