//! Effetti audio in tempo reale per Ruckus.
//!
//! Tutto lavora a 48 kHz su buffer stereo separati (`l`, `r`) e non alloca
//! durante `process`, quindi è sicuro da chiamare dal thread audio.

mod biquad;
pub mod fx;
pub mod loudness;
pub mod resample;
pub mod util;
pub mod voice;

pub use fx::{Chain, DenoiseMode, FxKind, FxParams, FxSlot, Sidechain};
pub use voice::{VoiceColor, VoicePreset, VoiceSettings, VoiceSpace, VoiceTone, VoiceVocoder};

/// Frequenza di lavoro interna del motore.
pub const SAMPLE_RATE: u32 = 48_000;
