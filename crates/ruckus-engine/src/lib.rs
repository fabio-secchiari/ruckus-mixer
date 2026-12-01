//! Motore audio di Ruckus.
//!
//! - [`Engine`] apre i dispositivi e mixa in tempo reale.
//! - [`soundboard::Library`] legge e decodifica la cartella dei suoni.
//! - [`list_devices`] e [`list_audio_apps`] servono alla UI per i menu.

mod appcapture;
pub mod config;
mod devices;
mod engine;
#[cfg(target_os = "linux")]
pub mod linux;
mod mixcore;
pub mod soundboard;
#[cfg(windows)]
mod winout;

pub use appcapture::{list_audio_apps, AppInfo};
pub use config::{BusId, EngineConfig, InputSource, InputStrip, OutputBus, Routes, Sends};
pub use devices::{is_vb_cable, list_devices, DeviceInfo, DeviceList};
pub use engine::{Engine, EngineStatus, MeterSnapshot, StripMeter};
pub use ruckus_dsp::{DenoiseMode, FxKind, FxParams, FxSlot, VoiceColor, VoicePreset, VoiceSettings, VoiceSpace, VoiceTone, VoiceVocoder};
pub use soundboard::{sound_key, PlayMode, SoundInfo};
