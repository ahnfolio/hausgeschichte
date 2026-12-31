//! Einstellungen der App in `einstellungen.json` neben `zuletzt.json`.

use std::io;
use std::path::Path;

use crate::anordnung::Anordnungen;
use serde::{Deserialize, Serialize};

/// Eine veröffentlichte Fassung für dieses System.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fassung {
    pub version: String,
    /// Seite des Releases im Browser.
    pub seite: String,
    pub url: String,
    pub sha256: String,
    /// Bytes.
    pub groesse: u64,
}

/// Tage als `2026-12-25`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Aktualisierung {
    /// Beim Start nachsehen.
    pub suchen: bool,
    /// An diesem Tag wurde zuletzt nachgesehen.
    pub gesucht: Option<String>,
    /// An diesem Tag wurde „Später“ gewählt.
    pub spaeter: Option<String>,
    pub gefunden: Option<Fassung>,
}

impl Default for Aktualisierung {
    fn default() -> Self {
        Self {
            suchen: true,
            gesucht: None,
            spaeter: None,
            gefunden: None,
        }
    }
}

/// Gewünschte Sprache der Oberfläche.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SprachWahl {
    /// Deutsch, wenn der Rechner deutsch eingestellt ist, sonst Englisch.
    #[default]
    System,
    Deutsch,
    Englisch,
}

/// Inhalt der Datei. Was diese Fassung nicht kennt, bleibt beim Speichern erhalten.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Einstellungen {
    pub sprache: SprachWahl,
    pub aktualisierung: Aktualisierung,
    /// Wie die Bereiche in den Ansichten stehen.
    #[serde(skip_serializing_if = "Anordnungen::ist_standard")]
    pub anordnung: Anordnungen,
    #[serde(flatten)]
    pub weitere: serde_json::Map<String, serde_json::Value>,
}

/// Liest die Datei; fehlt sie, gilt der Standard. Eine unlesbare ist ein Fehler, damit das
/// nächste Speichern sie nicht überschreibt.
pub fn laden(datei: &Path) -> Result<Einstellungen, String> {
    match std::fs::read_to_string(datei) {
        Ok(t) => serde_json::from_str(&t).map_err(|e| e.to_string()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Einstellungen::default()),
        Err(e) => Err(e.to_string()),
    }
}

/// Schreibt die Datei in einem Schritt, damit nie eine halbe daliegt.
pub fn speichern(datei: &Path, e: &Einstellungen) -> io::Result<()> {
    if let Some(ordner) = datei.parent() {
        std::fs::create_dir_all(ordner)?;
    }
    let neu = datei.with_extension(format!("{}.neu", std::process::id()));
    std::fs::write(&neu, serde_json::to_string_pretty(e)?)?;
    std::fs::rename(&neu, datei).inspect_err(|_| {
        let _ = std::fs::remove_file(&neu);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hin_und_zurueck() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("ordner/einstellungen.json");
        assert_eq!(laden(&p).unwrap(), Einstellungen::default());
        assert!(laden(&p).unwrap().aktualisierung.suchen);
        std::fs::create_dir(d.path().join("ordner")).unwrap();
        std::fs::write(
            &p,
            r#"{"spaetere_fassung": 3, "aktualisierung": {"suchen": false}}"#,
        )
        .unwrap();
        let mut e = laden(&p).unwrap();
        assert!(!e.aktualisierung.suchen);
        e.aktualisierung.gesucht = Some("2026-12-25".into());
        speichern(&p, &e).unwrap();
        assert_eq!(laden(&p).unwrap(), e);
        assert!(
            std::fs::read_to_string(&p)
                .unwrap()
                .contains("spaetere_fassung")
        );
        assert_eq!(std::fs::read_dir(p.parent().unwrap()).unwrap().count(), 1);
        // Eine Datei ohne das Feld (bis 0.6) folgt dem System.
        assert_eq!(e.sprache, SprachWahl::System);
        e.sprache = SprachWahl::Englisch;
        speichern(&p, &e).unwrap();
        assert!(
            std::fs::read_to_string(&p)
                .unwrap()
                .contains("\"sprache\": \"englisch\"")
        );
        assert_eq!(laden(&p).unwrap(), e);
        std::fs::write(&p, "{kaputt").unwrap();
        assert!(laden(&p).is_err());
    }
}
