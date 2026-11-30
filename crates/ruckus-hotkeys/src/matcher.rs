//! Logica delle scorciatoie, indipendente dal sistema operativo (e quindi testabile ovunque).

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::{HotkeyEvent, HotkeyOptions};

/// Modificatori, nell'ordine in cui li mostriamo.
pub const MODIFIERS: &[&str] = &["ControlLeft", "ControlRight", "AltLeft", "AltRight", "ShiftLeft", "ShiftRight", "MetaLeft", "MetaRight"];

pub fn is_modifier(code: &str) -> bool {
    MODIFIERS.contains(&code)
}

/// Ordine canonico: prima i modificatori, poi gli altri tasti.
pub fn canonical(keys: &[String]) -> Vec<String> {
    let mut v = keys.to_vec();
    v.sort_by_key(|k| (MODIFIERS.iter().position(|m| m == k).unwrap_or(99), k.clone()));
    v.dedup();
    v
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TriggerMode {
    /// Tasti premuti insieme: `Ctrl destro + Num 1`.
    Chord,
    /// Come Chord, e in più: premi e rilasci il tasto guida, poi il secondo tasto (`Ctrl destro`, poi `1`).
    Sequence,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Binding {
    pub action: String,
    pub keys: Vec<String>,
}

/// Cosa fare del tasto appena visto.
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    /// Non passare il tasto agli altri programmi.
    pub swallow: bool,
    pub events: Vec<HotkeyEvent>,
}

impl Outcome {
    fn pass() -> Self {
        Self::default()
    }
}

#[derive(Default)]
pub struct Matcher {
    bindings: Vec<Binding>,
    opts: HotkeyOptions,
    down: Vec<String>,
    /// Quando è stato premuto ciascun tasto in `down`.
    down_at: Vec<Instant>,
    /// Tasti principali di scorciatoie in corso: (tasto, azione, inghiottito).
    active: Vec<(String, String, bool)>,
    leader_candidate: Option<String>,
    leader: Option<(String, Instant)>,
    recording: bool,
}

impl Matcher {
    pub fn set_bindings(&mut self, bindings: Vec<Binding>) {
        self.bindings = bindings.into_iter().map(|b| Binding { keys: canonical(&b.keys), ..b }).filter(|b| !b.keys.is_empty()).collect();
    }

    pub fn set_options(&mut self, opts: HotkeyOptions) {
        self.opts = opts;
    }

    pub fn start_recording(&mut self) {
        self.recording = true;
        self.leader = None;
        self.leader_candidate = None;
    }

    pub fn cancel_recording(&mut self) {
        self.recording = false;
    }

    /// Toglie dai tasti premuti quelli che in realtà sono già stati rilasciati
    /// (Windows a volte non manda il rilascio, es. dopo Ctrl+Alt+Canc).
    pub fn prune(&mut self, is_down: impl Fn(&str) -> bool) {
        self.prune_stale(Duration::ZERO, Instant::now() + Duration::from_secs(1), is_down);
    }

    /// Come [`Matcher::prune`], ma solo per i tasti premuti da almeno `age`.
    pub fn prune_stale(&mut self, age: Duration, now: Instant, is_down: impl Fn(&str) -> bool) {
        let mut i = 0;
        while i < self.down.len() {
            let old = now.saturating_duration_since(self.down_at[i]) >= age;
            if old && !is_down(&self.down[i]) {
                self.down.remove(i);
                self.down_at.remove(i);
            } else {
                i += 1;
            }
        }
    }

    fn same_set(a: &[String], b: &[String]) -> bool {
        a.len() == b.len() && a.iter().all(|k| b.contains(k))
    }

    pub fn key_down(&mut self, code: &str, now: Instant) -> Outcome {
        if self.down.iter().any(|k| k == code) {
            // Ripetizione automatica: se è il tasto di una scorciatoia attiva continuiamo a nasconderlo.
            return match self.active.iter().find(|a| a.0 == code) {
                Some(a) => Outcome { swallow: a.2, events: vec![] },
                None => Outcome::pass(),
            };
        }
        self.down.push(code.to_string());
        self.down_at.push(now);

        if self.recording {
            if code == "Escape" && self.down.len() == 1 {
                self.recording = false;
                self.active.push((code.into(), String::new(), true));
                return Outcome { swallow: true, events: vec![HotkeyEvent::RecordCancelled] };
            }
            if is_modifier(code) {
                return Outcome::pass();
            }
            self.recording = false;
            self.active.push((code.into(), String::new(), true));
            return Outcome { swallow: true, events: vec![HotkeyEvent::Recorded { combo: canonical(&self.down) }] };
        }

        if !self.opts.enabled {
            return Outcome::pass();
        }

        if is_modifier(code) {
            self.leader_candidate = (self.opts.mode == TriggerMode::Sequence && self.down.len() == 1).then(|| code.to_string());
            return Outcome::pass();
        }
        self.leader_candidate = None;

        let mut hit: Option<String> = None;
        if self.opts.mode == TriggerMode::Sequence {
            if let Some((lead, t)) = self.leader.take() {
                if now.duration_since(t) <= Duration::from_millis(self.opts.sequence_timeout_ms as u64) && self.down.len() == 1 {
                    let seq = canonical(&[lead, code.to_string()]);
                    hit = self.bindings.iter().find(|b| b.keys == seq).map(|b| b.action.clone());
                }
            }
        }
        if hit.is_none() {
            hit = self.bindings.iter().find(|b| Self::same_set(&b.keys, &self.down)).map(|b| b.action.clone());
        }
        match hit {
            Some(action) => {
                let swallow = self.opts.swallow;
                self.active.push((code.into(), action.clone(), swallow));
                Outcome { swallow, events: vec![HotkeyEvent::Pressed { action }] }
            }
            None => Outcome::pass(),
        }
    }

    pub fn key_up(&mut self, code: &str, now: Instant) -> Outcome {
        if let Some(i) = self.down.iter().position(|k| k == code) {
            self.down.remove(i);
            self.down_at.remove(i);
        }
        let mut out = Outcome::pass();
        if let Some(pos) = self.active.iter().position(|a| a.0 == code) {
            let (_, action, swallow) = self.active.remove(pos);
            out.swallow = swallow;
            if !action.is_empty() {
                out.events.push(HotkeyEvent::Released { action });
            }
        }
        if self.leader_candidate.as_deref() == Some(code) {
            self.leader = Some((code.to_string(), now));
            self.leader_candidate = None;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(action: &str, keys: &[&str]) -> Binding {
        Binding { action: action.into(), keys: keys.iter().map(|s| s.to_string()).collect() }
    }

    fn m(mode: TriggerMode) -> Matcher {
        let mut m = Matcher::default();
        m.set_options(HotkeyOptions { mode, ..Default::default() });
        m.set_bindings(vec![b("pad1", &["Numpad1", "ControlRight"]), b("stop", &["ControlRight", "Numpad0"]), b("macro", &["F13"])]);
        m
    }

    fn pressed(o: &Outcome) -> Option<&str> {
        o.events.iter().find_map(|e| match e {
            HotkeyEvent::Pressed { action } => Some(action.as_str()),
            _ => None,
        })
    }

    #[test]
    fn chord_right_ctrl_only() {
        let mut m = m(TriggerMode::Chord);
        let t = Instant::now();
        assert_eq!(m.key_down("ControlRight", t), Outcome::pass());
        let o = m.key_down("Numpad1", t);
        assert_eq!(pressed(&o), Some("pad1"));
        assert!(o.swallow);
        let up = m.key_up("Numpad1", t);
        assert!(up.swallow);
        assert_eq!(up.events, vec![HotkeyEvent::Released { action: "pad1".into() }]);
        m.key_up("ControlRight", t);

        // Ctrl sinistro non deve attivare la scorciatoia del destro.
        m.key_down("ControlLeft", t);
        let o = m.key_down("Numpad1", t);
        assert_eq!(pressed(&o), None);
        assert!(!o.swallow);
    }

    #[test]
    fn single_key_and_repeat() {
        let mut m = m(TriggerMode::Chord);
        let t = Instant::now();
        assert_eq!(pressed(&m.key_down("F13", t)), Some("macro"));
        let rep = m.key_down("F13", t);
        assert!(rep.swallow && rep.events.is_empty(), "la ripetizione non riattiva");
        m.key_up("F13", t);
        // Con altri tasti premuti (es. W per camminare) la scorciatoia a un tasto non scatta: è un accordo diverso.
        m.key_down("KeyW", t);
        assert_eq!(pressed(&m.key_down("F13", t)), None);
    }

    #[test]
    fn sequence_mode() {
        let mut m = m(TriggerMode::Sequence);
        let t = Instant::now();
        m.key_down("ControlRight", t);
        m.key_up("ControlRight", t);
        assert_eq!(pressed(&m.key_down("Numpad0", t + Duration::from_millis(400))), Some("stop"));
        m.key_up("Numpad0", t);
        // Scaduto il tempo, niente.
        m.key_down("ControlRight", t);
        m.key_up("ControlRight", t);
        assert_eq!(pressed(&m.key_down("Numpad0", t + Duration::from_secs(3))), None);
    }

    #[test]
    fn recording() {
        let mut m = m(TriggerMode::Chord);
        let t = Instant::now();
        m.start_recording();
        m.key_down("AltLeft", t);
        let o = m.key_down("KeyP", t);
        assert!(o.swallow);
        assert_eq!(o.events, vec![HotkeyEvent::Recorded { combo: vec!["AltLeft".into(), "KeyP".into()] }]);
        assert!(m.key_up("KeyP", t).swallow);
        m.key_up("AltLeft", t);
        // Mentre registra non deve partire nulla.
        m.start_recording();
        m.key_down("ControlRight", t);
        let o = m.key_down("Numpad1", t);
        assert_eq!(pressed(&o), None);
        m.key_up("Numpad1", t);
        m.key_up("ControlRight", t);
        m.start_recording();
        assert_eq!(m.key_down("Escape", t).events, vec![HotkeyEvent::RecordCancelled]);
    }

    #[test]
    fn disabled_and_prune() {
        let mut m = m(TriggerMode::Chord);
        let t = Instant::now();
        m.key_down("ControlRight", t);
        // Appena premuto: anche se Windows lo desse per rilasciato non va tolto.
        m.prune_stale(Duration::from_secs(2), t, |_| false);
        assert_eq!(pressed(&m.key_down("F13", t)), None, "Ctrl dx è ancora premuto, F13 da solo non scatta");
        m.key_up("F13", t);
        m.prune(|_| false); // il rilascio di Ctrl si è perso
        assert_eq!(pressed(&m.key_down("F13", t)), Some("macro"));
        m.key_up("F13", t);
        m.set_options(HotkeyOptions { enabled: false, ..Default::default() });
        assert_eq!(pressed(&m.key_down("F13", t)), None);
    }
}
