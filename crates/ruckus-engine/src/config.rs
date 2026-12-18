//! Configurazione del mixer: canali, uscite, effetti. È quello che finisce nel file delle impostazioni.

use ruckus_dsp::{DenoiseMode, FxKind, FxParams, FxSlot, VoiceColor, VoiceSpace, VoiceTone, VoiceVocoder};
use serde::{Deserialize, Serialize};

/// Da dove arriva l'audio di un canale d'ingresso.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum InputSource {
    /// Un microfono o un altro dispositivo di registrazione. `device: None` = predefinito di Windows.
    Device { device: Option<String> },
    /// L'audio di un singolo programma (es. `brave.exe`). Solo Windows 10 2004+.
    App { exe: Option<String> },
    /// Tutto quello che esce da un dispositivo di riproduzione (loopback).
    Loopback { device: Option<String> },
    /// I suoni della soundboard.
    Soundboard,
}

/// Verso quali uscite va un canale.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Routes {
    /// Cuffie / casse: quello che senti tu.
    pub monitor: bool,
    /// Mic virtuale (VB-CABLE): quello che sentono gli altri.
    pub virtual_mic: bool,
}

/// Quanto di un canale arriva a ciascuna uscita (in dB, 0 = tutto). Es. la soundboard più bassa in cuffia.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Sends {
    pub monitor_db: f32,
    pub virtual_mic_db: f32,
}

impl Sends {
    pub fn get(&self, bus: BusId) -> f32 {
        match bus {
            BusId::Monitor => self.monitor_db,
            BusId::VirtualMic => self.virtual_mic_db,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct InputStrip {
    pub id: String,
    pub name: String,
    pub source: InputSource,
    pub gain_db: f32,
    pub mute: bool,
    /// I canali voce comandano il ducking degli altri.
    #[serde(default)]
    pub voice: bool,
    pub routes: Routes,
    /// Livello verso ciascuna uscita. Assente nei file vecchi: 0 dB.
    #[serde(default)]
    pub sends: Sends,
    pub chain: Vec<FxSlot>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum BusId {
    Monitor,
    VirtualMic,
}

impl BusId {
    pub const ALL: [BusId; 2] = [BusId::Monitor, BusId::VirtualMic];
    pub fn index(self) -> usize {
        match self {
            BusId::Monitor => 0,
            BusId::VirtualMic => 1,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct OutputBus {
    pub name: String,
    /// Id del dispositivo (vedi [`crate::DeviceInfo::id`]). `None` = predefinito o ricerca automatica.
    pub device: Option<String>,
    pub gain_db: f32,
    pub mute: bool,
    pub chain: Vec<FxSlot>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct EngineConfig {
    pub inputs: Vec<InputStrip>,
    pub monitor: OutputBus,
    pub virtual_mic: OutputBus,
    /// Margine dei buffer tra dispositivi diversi. Più basso = meno ritardo, più rischio di scatti.
    #[serde(default = "default_latency")]
    pub latency_ms: u32,
    /// Su Windows apre il mic virtuale in modalità esclusiva, così la condivisione dello schermo
    /// di Discord non cattura la voce una seconda volta. Se il dispositivo non lo accetta si torna al normale.
    #[serde(default = "yes")]
    pub exclusive_virtual_mic: bool,
}

fn default_latency() -> u32 {
    15
}

fn yes() -> bool {
    true
}

impl EngineConfig {
    pub fn bus(&self, id: BusId) -> &OutputBus {
        match id {
            BusId::Monitor => &self.monitor,
            BusId::VirtualMic => &self.virtual_mic,
        }
    }

    pub fn bus_mut(&mut self, id: BusId) -> &mut OutputBus {
        match id {
            BusId::Monitor => &mut self.monitor,
            BusId::VirtualMic => &mut self.virtual_mic,
        }
    }

    /// Aggiorna configurazioni salvate da versioni precedenti (es. aggiunge l'effetto «Voce» ai microfoni).
    /// Aggiorna configurazioni salvate da versioni precedenti: ogni ingresso ha l'effetto «Voce»
    /// (sui microfoni dopo il gate, sugli altri all'inizio) e i vecchi preset diventano gruppi.
    pub fn migrate(&mut self) {
        for s in self.inputs.iter_mut() {
            if !s.chain.iter().any(|f| f.params.kind() == FxKind::Voice) {
                let pos = s.chain.iter().position(|f| f.params.kind() == FxKind::Gate).map(|p| p + 1).unwrap_or(0);
                s.chain.insert(pos, voice_off());
            }
            for f in s.chain.iter_mut().filter(|f| f.params.kind() == FxKind::Voice) {
                f.params = f.params.clamped();
            }
        }
    }

    pub fn input(&self, id: &str) -> Option<&InputStrip> {
        self.inputs.iter().find(|s| s.id == id)
    }
}

/// Effetto «Voce» spento, pronto da accendere.
pub fn voice_off() -> FxSlot {
    FxSlot::new(
        false,
        FxParams::Voice {
            tone: VoiceTone::Normale,
            vocoder: VoiceVocoder::Nessuno,
            color: VoiceColor::Nessuno,
            space: VoiceSpace::Nessuno,
            mix: 100.0,
            pitch: 0.0,
            preset: None,
        },
    )
}

pub fn eq_flat() -> FxSlot {
    FxSlot::new(false, FxParams::Eq { low_db: 0.0, mid_db: 0.0, high_db: 0.0 })
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            inputs: vec![
                InputStrip {
                    id: "mic".into(),
                    name: "Microfono".into(),
                    source: InputSource::Device { device: None },
                    gain_db: 0.0,
                    mute: false,
                    voice: true,
                    routes: Routes { monitor: false, virtual_mic: true },
                    sends: Sends::default(),
                    chain: vec![
                        FxSlot::new(true, FxParams::Denoise { mode: DenoiseMode::Light }),
                        FxSlot::new(true, FxParams::Gate { threshold_db: -42.0, release_ms: 120.0 }),
                        voice_off(),
                        FxSlot::new(false, FxParams::Eq { low_db: -2.0, mid_db: 0.0, high_db: 2.0 }),
                        FxSlot::new(true, FxParams::Compressor { amount: 35.0 }),
                    ],
                },
                InputStrip {
                    id: "app".into(),
                    name: "App".into(),
                    source: InputSource::App { exe: None },
                    gain_db: -8.0,
                    mute: false,
                    voice: false,
                    routes: Routes { monitor: false, virtual_mic: true },
                    sends: Sends::default(),
                    chain: vec![voice_off(), FxSlot::new(false, FxParams::Ducking { depth_db: -12.0 }), eq_flat()],
                },
                InputStrip {
                    id: "soundboard".into(),
                    name: "Soundboard".into(),
                    source: InputSource::Soundboard,
                    gain_db: -3.0,
                    mute: false,
                    voice: false,
                    routes: Routes { monitor: true, virtual_mic: true },
                    sends: Sends::default(),
                    chain: vec![FxSlot::new(true, FxParams::Normalize { target_lufs: -16.0 }), voice_off(), eq_flat()],
                },
            ],
            monitor: OutputBus {
                name: "Cuffie".into(),
                device: None,
                gain_db: 0.0,
                mute: false,
                chain: vec![eq_flat(), FxSlot::new(false, FxParams::Limiter { ceiling_db: -1.0 })],
            },
            virtual_mic: OutputBus {
                name: "Mic virtuale".into(),
                device: None,
                gain_db: 0.0,
                mute: false,
                chain: vec![FxSlot::new(true, FxParams::Limiter { ceiling_db: -1.0 }), eq_flat()],
            },
            latency_ms: default_latency(),
            exclusive_virtual_mic: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrate_adds_voice_after_gate() {
        let mut c = EngineConfig::default();
        c.inputs[0].chain.retain(|f| f.params.kind() != FxKind::Voice);
        c.migrate();
        let kinds: Vec<_> = c.inputs[0].chain.iter().map(|f| f.params.kind()).collect();
        assert_eq!(kinds[..3], [FxKind::Denoise, FxKind::Gate, FxKind::Voice]);
        c.migrate();
        assert_eq!(c.inputs[0].chain.len(), 5, "una sola volta");
        // Anche app e soundboard hanno la voce.
        assert!(c.inputs.iter().all(|s| s.chain.iter().filter(|f| f.params.kind() == FxKind::Voice).count() == 1));
    }

    #[test]
    fn roundtrip_json() {
        let c = EngineConfig::default();
        let j = serde_json::to_string_pretty(&c).unwrap();
        let back: EngineConfig = serde_json::from_str(&j).unwrap();
        assert_eq!(back, c);
    }
}
