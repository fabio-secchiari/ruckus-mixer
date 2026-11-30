//! Libreria della soundboard: legge una cartella, decodifica i file e li tiene in memoria pronti da suonare.
//!
//! Struttura delle cartelle:
//! ```text
//! soundboard/
//! ├── bonk.wav             -> categoria "Generale"
//! ├── Meme/
//! │   ├── vine-boom.mp3    -> categoria "Meme"
//! │   └── bruh.ogg
//! └── Musica/
//!     └── ascensore.ogg    -> categoria "Musica"
//! ```

use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ruckus_dsp::loudness::integrated_lufs;
use ruckus_dsp::resample::resample_buffer;
use ruckus_dsp::SAMPLE_RATE;
use serde::{Deserialize, Serialize};
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

/// Categoria per i file direttamente nella cartella principale.
pub const ROOT_CATEGORY: &str = "Generale";
/// Oltre questa durata il file viene troncato (protegge la memoria da un album intero messo per sbaglio).
pub const MAX_SECONDS: usize = 300;
const EXTENSIONS: &[&str] = &["mp3", "wav", "ogg", "oga", "flac", "m4a", "aac", "mp4"];

/// Come si comporta un suono quando premi il tasto.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum PlayMode {
    /// Suona una volta fino alla fine.
    #[default]
    Once,
    /// Ripete finché non lo ripremi.
    Loop,
    /// Suona solo finché tieni premuto.
    Hold,
}

/// Un suono come lo vede la UI.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct SoundInfo {
    /// Percorso relativo con `/`, es. `Meme/vine-boom.mp3`. È la chiave stabile per scorciatoie e impostazioni.
    pub id: String,
    pub name: String,
    pub category: String,
    pub file: String,
    /// Durata in secondi; `None` finché il file non è stato decodificato.
    pub duration: Option<f32>,
    /// Errore di decodifica, se il file non si può leggere.
    pub error: Option<String>,
}

/// Audio decodificato a 48 kHz stereo.
pub struct SoundData {
    pub l: Vec<f32>,
    pub r: Vec<f32>,
    pub lufs: Option<f32>,
}

impl SoundData {
    pub fn frames(&self) -> usize {
        self.l.len()
    }
}

/// Chiave numerica per un id di suono (usata nel thread audio, dove non si maneggiano stringhe).
pub fn sound_key(id: &str) -> u64 {
    // FNV-1a: stabile tra avvii, niente dipendenze.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in id.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h.max(1)
}

#[derive(Default)]
pub struct Library {
    root: Option<PathBuf>,
    sounds: Vec<SoundInfo>,
    data: HashMap<String, Arc<SoundData>>,
}

impl Library {
    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    pub fn sounds(&self) -> &[SoundInfo] {
        &self.sounds
    }

    pub fn get(&self, id: &str) -> Option<Arc<SoundData>> {
        self.data.get(id).cloned()
    }

    /// Elenca i file della cartella senza decodificarli.
    pub fn scan(root: &Path) -> Vec<SoundInfo> {
        let mut out = Vec::new();
        for entry in walkdir::WalkDir::new(root).max_depth(3).sort_by_file_name().into_iter().flatten() {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let ext = path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase());
            if !ext.as_deref().is_some_and(|e| EXTENSIONS.contains(&e)) {
                continue;
            }
            let Ok(rel) = path.strip_prefix(root) else { continue };
            let parts: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
            let category = if parts.len() > 1 { parts[0].clone() } else { ROOT_CATEGORY.to_string() };
            let file = parts.last().cloned().unwrap_or_default();
            let name = Path::new(&file).file_stem().map(|s| prettify(&s.to_string_lossy())).unwrap_or_default();
            out.push(SoundInfo { id: parts.join("/"), name, category, file, duration: None, error: None });
        }
        out
    }

    /// Legge la cartella e decodifica tutti i file. Lento: va chiamato fuori dal thread della UI.
    pub fn load(root: &Path) -> Library {
        Self::load_with(root, None)
    }

    /// Come [`Library::load`], ma riusa i file già decodificati in `prev` (se la cartella è la stessa).
    pub fn load_with(root: &Path, prev: Option<&Library>) -> Library {
        let prev = prev.filter(|p| p.root.as_deref() == Some(root));
        let mut sounds = Self::scan(root);
        let mut data = HashMap::new();
        for s in sounds.iter_mut() {
            if let Some(old) = prev.and_then(|p| p.data.get(&s.id)) {
                s.duration = Some(old.frames() as f32 / SAMPLE_RATE as f32);
                data.insert(s.id.clone(), old.clone());
                continue;
            }
            match decode_file(&root.join(&s.id)) {
                Ok(d) => {
                    s.duration = Some(d.frames() as f32 / SAMPLE_RATE as f32);
                    data.insert(s.id.clone(), Arc::new(d));
                }
                Err(e) => {
                    log::warn!("soundboard: impossibile leggere {}: {e}", s.id);
                    s.error = Some(e.to_string());
                }
            }
        }
        Library { root: Some(root.to_path_buf()), sounds, data }
    }
}

/// `vine-boom_2` -> `Vine boom 2`
fn prettify(stem: &str) -> String {
    let s: String = stem.chars().map(|c| if c == '_' || c == '-' { ' ' } else { c }).collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = s.chars();
    match chars.next() {
        Some(f) => f.to_uppercase().collect::<String>() + chars.as_str(),
        None => s,
    }
}

#[derive(Debug, thiserror::Error)]
pub enum DecodeError {
    #[error("file non trovato o non leggibile: {0}")]
    Io(#[from] std::io::Error),
    #[error("formato non supportato")]
    Unsupported,
    #[error("il file non contiene audio")]
    Empty,
    #[error("errore di decodifica: {0}")]
    Decode(String),
}

/// Decodifica un file audio qualsiasi in stereo a 48 kHz.
pub fn decode_file(path: &Path) -> Result<SoundData, DecodeError> {
    let file = File::open(path)?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(|_| DecodeError::Unsupported)?;
    let track = format.default_track(TrackType::Audio).ok_or(DecodeError::Unsupported)?;
    let track_id = track.id;
    let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or(DecodeError::Unsupported)?;
    let mut decoder =
        symphonia::default::get_codecs().make_audio_decoder(params, &AudioDecoderOptions::default()).map_err(|_| DecodeError::Unsupported)?;

    let mut rate = 0u32;
    let (mut l, mut r) = (Vec::<f32>::new(), Vec::<f32>::new());
    let mut planes: Vec<Vec<f32>> = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(SymError::ResetRequired) => break,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(DecodeError::Decode(e.to_string())),
        };
        if packet.track_id != track_id {
            continue;
        }
        let buf = match decoder.decode(&packet) {
            Ok(b) => b,
            Err(SymError::DecodeError(_)) | Err(SymError::IoError(_)) => continue,
            Err(e) => return Err(DecodeError::Decode(e.to_string())),
        };
        rate = buf.spec().rate();
        buf.copy_to_vecs_planar(&mut planes);
        match planes.len() {
            0 => continue,
            1 => {
                l.extend_from_slice(&planes[0]);
                r.extend_from_slice(&planes[0]);
            }
            _ => {
                l.extend_from_slice(&planes[0]);
                r.extend_from_slice(&planes[1]);
            }
        }
        if rate > 0 && l.len() > MAX_SECONDS * rate as usize {
            l.truncate(MAX_SECONDS * rate as usize);
            r.truncate(MAX_SECONDS * rate as usize);
            break;
        }
    }
    if l.is_empty() || rate == 0 {
        return Err(DecodeError::Empty);
    }
    if rate != SAMPLE_RATE {
        l = resample_buffer(&l, rate, SAMPLE_RATE);
        r = resample_buffer(&r, rate, SAMPLE_RATE);
    }
    let lufs = integrated_lufs(&l, &r);
    Ok(SoundData { l, r, lufs })
}

// ---------------------------------------------------------------------------
// Riproduzione (thread audio)
// ---------------------------------------------------------------------------

pub(crate) const MAX_VOICES: usize = 16;
const FADE_FRAMES: f32 = 480.0; // 10 ms di dissolvenza quando fermi un suono

pub(crate) struct Voice {
    pub key: u64,
    pub data: Arc<SoundData>,
    pub pos: usize,
    pub gain: f32,
    pub mode: PlayMode,
    /// `Some(g)` mentre si sta spegnendo.
    pub fade: Option<f32>,
}

impl Voice {
    pub fn new(key: u64, data: Arc<SoundData>, gain: f32, mode: PlayMode) -> Self {
        Self { key, data, pos: 0, gain, mode, fade: None }
    }

    pub fn stop(&mut self) {
        if self.fade.is_none() {
            self.fade = Some(1.0);
        }
    }

    /// Aggiunge il suono ai buffer. Ritorna `false` quando ha finito.
    pub fn render(&mut self, l: &mut [f32], r: &mut [f32], extra_gain: f32) -> bool {
        let n = self.data.frames();
        if n == 0 {
            return false;
        }
        let g = self.gain * extra_gain;
        for i in 0..l.len() {
            if self.pos >= n {
                if self.mode == PlayMode::Once {
                    return false;
                }
                self.pos = 0; // Loop e Hold ricominciano
            }
            let mut gi = g;
            if let Some(f) = self.fade.as_mut() {
                *f -= 1.0 / FADE_FRAMES;
                if *f <= 0.0 {
                    return false;
                }
                gi *= *f;
            }
            l[i] += self.data.l[self.pos] * gi;
            r[i] += self.data.r[self.pos] * gi;
            self.pos += 1;
        }
        true
    }

    pub fn progress(&self) -> f32 {
        let n = self.data.frames().max(1);
        self.pos as f32 / n as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_keys() {
        assert_eq!(prettify("vine-boom_2"), "Vine boom 2");
        assert_eq!(prettify("  "), "");
        assert_eq!(sound_key("Meme/a.mp3"), sound_key("Meme/a.mp3"));
        assert_ne!(sound_key("Meme/a.mp3"), sound_key("Meme/b.mp3"));
    }

    fn write_wav(path: &Path, rate: u32, secs: f32) {
        // WAV PCM 16 bit mono minimale.
        let n = (rate as f32 * secs) as u32;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + n * 2).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * 2).to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(n * 2).to_le_bytes());
        for i in 0..n {
            let v = ((i as f32 * 440.0 * 2.0 * std::f32::consts::PI / rate as f32).sin() * 8000.0) as i16;
            b.extend_from_slice(&v.to_le_bytes());
        }
        std::fs::write(path, b).unwrap();
    }

    #[test]
    fn scans_categories_and_decodes() {
        let dir = std::env::temp_dir().join(format!("ruckus-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Meme")).unwrap();
        write_wav(&dir.join("bonk.wav"), 44_100, 0.5);
        write_wav(&dir.join("Meme").join("vine_boom.wav"), 48_000, 1.0);
        std::fs::write(dir.join("note.txt"), "non un suono").unwrap();

        let lib = Library::load(&dir);
        let ids: Vec<_> = lib.sounds().iter().map(|s| (s.id.as_str(), s.category.as_str())).collect();
        assert_eq!(ids, vec![("Meme/vine_boom.wav", "Meme"), ("bonk.wav", ROOT_CATEGORY)]);
        let bonk = lib.get("bonk.wav").unwrap();
        assert!((bonk.frames() as i64 - 24_000).abs() < 10, "ricampionato a 48 kHz");
        assert!(bonk.lufs.is_some());
        assert_eq!(lib.sounds()[0].name, "Vine boom");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn voice_once_ends_and_loop_wraps() {
        let data = Arc::new(SoundData { l: vec![0.5; 100], r: vec![0.5; 100], lufs: None });
        let (mut l, mut r) = (vec![0.0; 64], vec![0.0; 64]);
        let mut v = Voice::new(1, data.clone(), 1.0, PlayMode::Once);
        assert!(v.render(&mut l, &mut r, 1.0));
        assert!(!v.render(&mut l, &mut r, 1.0));
        let mut v = Voice::new(1, data, 1.0, PlayMode::Loop);
        for _ in 0..10 {
            assert!(v.render(&mut l, &mut r, 1.0));
        }
        v.stop();
        let mut done = false;
        for _ in 0..20 {
            if !v.render(&mut l, &mut r, 1.0) {
                done = true;
                break;
            }
        }
        assert!(done, "dopo stop la voce deve finire con la dissolvenza");
    }
}
