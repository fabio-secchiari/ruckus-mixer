//! Elenco e ricerca dei dispositivi audio (WASAPI su Windows, tramite cpal).

use cpal::traits::{DeviceTrait, HostTrait};
use serde::Serialize;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct DeviceInfo {
    /// Identificatore stabile da salvare nelle impostazioni.
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct DeviceList {
    pub inputs: Vec<DeviceInfo>,
    pub outputs: Vec<DeviceInfo>,
    /// Il dispositivo VB-CABLE trovato tra le uscite, se c'è.
    pub vb_cable: Option<DeviceInfo>,
}

/// Riconosce VB-CABLE (anche le varianti A/B) tra i dispositivi di riproduzione, senza confonderlo con Voicemeeter.
pub fn is_vb_cable(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("vb-audio virtual cable") || (n.contains("cable") && n.contains("input") && !n.contains("voicemeeter"))
}

fn info(d: &cpal::Device, default_id: &Option<String>) -> Option<DeviceInfo> {
    let id = d.id().ok()?.to_string();
    let name = d.description().map(|x| x.name().to_string()).unwrap_or_else(|_| id.clone());
    Some(DeviceInfo { is_default: default_id.as_deref() == Some(id.as_str()), id, name })
}

pub fn list_devices() -> DeviceList {
    let host = cpal::default_host();
    let def_in = host.default_input_device().and_then(|d| d.id().ok()).map(|i| i.to_string());
    let def_out = host.default_output_device().and_then(|d| d.id().ok()).map(|i| i.to_string());
    let inputs: Vec<_> = host.input_devices().map(|it| it.filter_map(|d| info(&d, &def_in)).collect()).unwrap_or_default();
    let outputs: Vec<_> = host.output_devices().map(|it| it.filter_map(|d| info(&d, &def_out)).collect()).unwrap_or_default();
    let vb_cable = outputs.iter().find(|d| is_vb_cable(&d.name)).cloned();
    DeviceList { inputs, outputs, vb_cable }
}

fn by_id(devices: impl Iterator<Item = cpal::Device>, id: &str) -> Option<cpal::Device> {
    let mut by_name = None;
    for d in devices {
        if d.id().map(|i| i.to_string()).as_deref() == Ok(id) {
            return Some(d);
        }
        // Se l'id è cambiato (driver reinstallato) ripieghiamo su un nome uguale.
        if by_name.is_none() && d.description().map(|x| x.name() == id).unwrap_or(false) {
            by_name = Some(d);
        }
    }
    by_name
}

pub(crate) fn find_input(id: Option<&str>) -> Option<cpal::Device> {
    let host = cpal::default_host();
    match id {
        Some(id) => by_id(host.input_devices().ok()?, id),
        None => host.default_input_device(),
    }
}

pub(crate) fn find_output(id: Option<&str>) -> Option<cpal::Device> {
    let host = cpal::default_host();
    match id {
        Some(id) => by_id(host.output_devices().ok()?, id),
        None => host.default_output_device(),
    }
}

/// Uscita del mic virtuale: quella configurata, altrimenti VB-CABLE se installato.
pub(crate) fn find_virtual_mic(id: Option<&str>) -> Option<cpal::Device> {
    if let Some(id) = id {
        return find_output(Some(id));
    }
    let host = cpal::default_host();
    host.output_devices().ok()?.find(|d| d.description().map(|x| is_vb_cable(x.name())).unwrap_or(false))
}

pub(crate) fn device_name(d: &cpal::Device) -> String {
    d.description().map(|x| x.name().to_string()).unwrap_or_else(|_| "?".into())
}

pub(crate) fn same_device(a: &cpal::Device, b: &cpal::Device) -> bool {
    match (a.id(), b.id()) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::is_vb_cable;

    #[test]
    fn vb_cable_names() {
        assert!(is_vb_cable("CABLE Input (VB-Audio Virtual Cable)"));
        assert!(is_vb_cable("CABLE-A Input (VB-Audio Cable A)"));
        assert!(!is_vb_cable("VoiceMeeter Aux Input (VB-Audio VoiceMeeter AUX VAIO)"));
        assert!(!is_vb_cable("VoiceMeeter Input (VB-Audio VoiceMeeter VAIO)"));
        assert!(!is_vb_cable("Altoparlanti (Logitech G432 Gaming Headset)"));
    }
}
