//! Zuletzt geöffnete Projektdateien, gespeichert als JSON-Liste.

use std::path::{Path, PathBuf};

/// Ordner im Einstellungsordner des Systems.
pub const ORDNER: &str = "Hausgeschichte";

/// Höchstens so viele Einträge werden gemerkt.
pub const MAX: usize = 12;

/// `…/Hausgeschichte/zuletzt.json` im Einstellungsordner des Systems.
pub fn standard_datei() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join(ORDNER).join("zuletzt.json"))
}

/// Liest die Liste; eine fehlende oder kaputte Datei ergibt eine leere Liste.
pub fn laden(datei: &Path) -> Vec<PathBuf> {
    std::fs::read_to_string(datei)
        .ok()
        .and_then(|t| serde_json::from_str::<Vec<PathBuf>>(&t).ok())
        .unwrap_or_default()
}

/// Setzt `pfad` an den Anfang, entfernt Doppelte, kürzt auf [`MAX`] und speichert.
pub fn merken(datei: &Path, pfad: &Path) -> Vec<PathBuf> {
    let mut liste = laden(datei);
    liste.retain(|p| p != pfad);
    liste.insert(0, pfad.to_path_buf());
    liste.truncate(MAX);
    speichern(datei, &liste);
    liste
}

/// Entfernt `pfad` aus der Liste.
pub fn vergessen(datei: &Path, pfad: &Path) -> Vec<PathBuf> {
    let mut liste = laden(datei);
    liste.retain(|p| p != pfad);
    speichern(datei, &liste);
    liste
}

fn speichern(datei: &Path, liste: &[PathBuf]) {
    if let Some(ordner) = datei.parent() {
        let _ = std::fs::create_dir_all(ordner);
    }
    if let Ok(json) = serde_json::to_string_pretty(liste) {
        let _ = std::fs::write(datei, json);
    }
}
