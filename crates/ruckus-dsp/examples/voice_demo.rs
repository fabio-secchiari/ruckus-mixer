//! Fa passare un file WAV attraverso l'effetto Voce e scrive il risultato, per ascoltare
//! e ritoccare gli effetti senza avviare l'app.
//!
//! ```text
//! cargo run --release -p ruckus-dsp --example voice_demo -- ingresso.wav uscita.wav gangster [tono] [mix]
//! ```
//! Ingresso: WAV PCM 16 bit, mono o stereo, a 48 kHz (es. `ffmpeg -i voce.m4a -ar 48000 -ac 1 voce.wav`).
//! Il terzo argomento è il vocoder (`nessuno`, `robot`, `tetris`, `gangster`, `macarena`…),
//! il quarto il tono (`normale`, `autotune`…), il quinto il mix in % (100 di default).

use std::fs;

use ruckus_dsp::voice::VoiceFx;
use ruckus_dsp::{VoiceColor, VoiceSettings, VoiceSpace, VoiceTone, VoiceVocoder};

fn parse<T: serde::de::DeserializeOwned>(s: &str) -> T {
    serde_json::from_str(&format!("\"{s}\"")).unwrap_or_else(|_| panic!("valore sconosciuto: {s}"))
}

/// Legge un WAV PCM 16 bit e restituisce i campioni mono.
fn read_wav(path: &str) -> Vec<f32> {
    let b = fs::read(path).expect("file d'ingresso");
    assert!(&b[0..4] == b"RIFF" && &b[8..12] == b"WAVE", "non è un WAV");
    let mut i = 12;
    let (mut channels, mut rate, mut bits) = (1usize, 0u32, 0u16);
    while i + 8 <= b.len() {
        let id = &b[i..i + 4];
        let len = u32::from_le_bytes(b[i + 4..i + 8].try_into().unwrap()) as usize;
        let body = &b[i + 8..(i + 8 + len).min(b.len())];
        if id == b"fmt " {
            channels = u16::from_le_bytes([body[2], body[3]]) as usize;
            rate = u32::from_le_bytes(body[4..8].try_into().unwrap());
            bits = u16::from_le_bytes([body[14], body[15]]);
        } else if id == b"data" {
            assert!(bits == 16, "serve PCM a 16 bit");
            assert!(rate == ruckus_dsp::SAMPLE_RATE, "serve un WAV a 48 kHz");
            return body
                .chunks_exact(2 * channels)
                .map(|f| f.as_chunks::<2>().0.iter().map(|s| i16::from_le_bytes(*s) as f32 / 32768.0).sum::<f32>() / channels as f32)
                .collect();
        }
        i += 8 + len + (len & 1);
    }
    panic!("nessun blocco data");
}

fn write_wav(path: &str, x: &[f32]) {
    let rate = ruckus_dsp::SAMPLE_RATE;
    let mut b = Vec::with_capacity(44 + x.len() * 2);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + x.len() as u32 * 2).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&(x.len() as u32 * 2).to_le_bytes());
    for s in x {
        b.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    fs::write(path, b).expect("file d'uscita");
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 4 {
        eprintln!("uso: voice_demo ingresso.wav uscita.wav <vocoder> [tono] [mix]");
        std::process::exit(2);
    }
    let settings = VoiceSettings {
        tone: a.get(4).map(|s| parse::<VoiceTone>(s)).unwrap_or_default(),
        vocoder: parse::<VoiceVocoder>(&a[3]),
        color: VoiceColor::Nessuno,
        space: VoiceSpace::Nessuno,
    };
    let mix: f32 = a.get(5).and_then(|s| s.parse().ok()).unwrap_or(100.0);
    let input = read_wav(&a[1]);
    let mut fx = VoiceFx::new(settings, mix, 0.0);
    let (mut l, mut r) = (input.clone(), input);
    for (cl, cr) in l.chunks_mut(480).zip(r.chunks_mut(480)) {
        fx.process(cl, cr);
    }
    write_wav(&a[2], &l);
}
