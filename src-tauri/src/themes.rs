//! Temi dell'interfaccia: file JSON nella cartella `themes` dei dati dell'app.
//!
//! Qui si gestiscono solo i file; la validazione dei colori e l'applicazione le fa la UI.
//! Il formato è descritto in `docs/TEMI.md`.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Manager};

/// Limite di dimensione di un file tema: basta e avanza, e protegge da file sbagliati.
const MAX_BYTES: u64 = 256 * 1024;

#[derive(Serialize)]
pub struct ThemeFile {
    /// Nome del file, es. `tramonto.json`.
    pub file: String,
    /// Contenuto JSON così com'è.
    pub content: String,
}

pub fn dir(app: &AppHandle) -> Result<PathBuf, String> {
    let d = app.path().app_config_dir().map_err(|e| e.to_string())?.join("themes");
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    Ok(d)
}

/// Un nome di file sicuro: niente percorsi, solo `.json`.
fn safe_name(name: &str) -> Result<String, String> {
    let stem: String = Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c.to_ascii_lowercase() } else { '-' })
        .collect();
    let stem = stem.trim_matches('-');
    if stem.is_empty() {
        return Err("nome del file non valido".into());
    }
    Ok(format!("{stem}.json"))
}

/// Controllo minimo: JSON valido con `name` e `colors`.
fn check(content: &str) -> Result<(), String> {
    let v: serde_json::Value = serde_json::from_str(content).map_err(|e| format!("non è un JSON valido: {e}"))?;
    if !v.get("name").is_some_and(|n| n.is_string()) {
        return Err("manca il campo \"name\"".into());
    }
    if !v.get("colors").is_some_and(|c| c.is_object()) {
        return Err("manca l'oggetto \"colors\"".into());
    }
    Ok(())
}

pub fn list(app: &AppHandle) -> Result<Vec<ThemeFile>, String> {
    let d = dir(app)?;
    let mut out = Vec::new();
    for e in std::fs::read_dir(&d).map_err(|e| e.to_string())?.flatten() {
        let p = e.path();
        if p.extension().and_then(|x| x.to_str()).map(|x| x.eq_ignore_ascii_case("json")) != Some(true) {
            continue;
        }
        if e.metadata().map(|m| m.len() > MAX_BYTES).unwrap_or(true) {
            continue;
        }
        if let Ok(content) = std::fs::read_to_string(&p) {
            out.push(ThemeFile { file: e.file_name().to_string_lossy().into_owned(), content });
        }
    }
    out.sort_by(|a, b| a.file.cmp(&b.file));
    Ok(out)
}

/// Copia un file tema scelto dall'utente nella cartella dei temi. Ritorna il nome con cui è stato salvato.
pub fn import(app: &AppHandle, src: &Path) -> Result<String, String> {
    if std::fs::metadata(src).map_err(|e| e.to_string())?.len() > MAX_BYTES {
        return Err("file troppo grande per essere un tema".into());
    }
    let content = std::fs::read_to_string(src).map_err(|e| e.to_string())?;
    check(&content)?;
    let name = safe_name(&src.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default())?;
    std::fs::write(dir(app)?.join(&name), content).map_err(|e| e.to_string())?;
    Ok(name)
}

/// Salva un tema (es. la copia di uno integrato da modificare).
pub fn save(app: &AppHandle, name: &str, content: &str) -> Result<String, String> {
    check(content)?;
    let name = safe_name(name)?;
    std::fs::write(dir(app)?.join(&name), content).map_err(|e| e.to_string())?;
    Ok(name)
}

pub fn delete(app: &AppHandle, file: &str) -> Result<(), String> {
    let name = safe_name(file)?;
    std::fs::remove_file(dir(app)?.join(name)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_checks() {
        assert_eq!(safe_name("Il Mio Tema.json").unwrap(), "il-mio-tema.json");
        assert_eq!(safe_name("..\\..\\evil.json").unwrap(), "evil.json");
        assert!(safe_name("....json").is_err());
        assert!(check(r#"{"name":"x","colors":{}}"#).is_ok());
        assert!(check(r#"{"name":"x"}"#).is_err());
        assert!(check("non json").is_err());
    }
}
