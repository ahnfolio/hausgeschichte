//! In welche Projekte eine KI eintragen darf. Gilt nur auf diesem Rechner und nur für den Pfad;
//! mit der Projektdatei wandert die Erlaubnis nicht mit. Verweise und andere Schreibweisen des
//! Pfads zählen als dieselbe Datei, damit das Ausschalten überall gilt.

use std::path::{Path, PathBuf};

use crate::datei::gleiche_datei;
use crate::zuletzt;

/// `ki.json` neben der Liste der zuletzt geöffneten Projekte.
fn datei(zuletzt_datei: &Path) -> PathBuf {
    zuletzt_datei.with_file_name("ki.json")
}

/// Darf eine KI in diese Projektdatei eintragen? Im Zweifel nicht.
pub fn erlaubt(zuletzt_datei: Option<&Path>, projekt: &Path) -> bool {
    zuletzt_datei.is_some_and(|z| {
        zuletzt::laden(&datei(z))
            .iter()
            .any(|p| gleiche_datei(p, projekt))
    })
}

/// Erlaubt oder verbietet es.
pub fn setzen(zuletzt_datei: Option<&Path>, projekt: &Path, an: bool) -> Result<(), String> {
    let datei = datei(zuletzt_datei.ok_or(tr!(
        "Die Einstellungen lassen sich hier nicht speichern.",
        "The settings cannot be saved here."
    ))?);
    let mut liste = zuletzt::laden(&datei);
    liste.retain(|p| !gleiche_datei(p, projekt));
    if an {
        // der wirkliche Ort: Ein Verweis könnte später auf eine andere Datei zeigen
        liste.push(projekt.canonicalize().unwrap_or_else(|_| projekt.into()));
    }
    let json = serde_json::to_string_pretty(&liste).map_err(|e| e.to_string())?;
    if let Some(ordner) = datei.parent() {
        std::fs::create_dir_all(ordner).map_err(|e| e.to_string())?;
    }
    std::fs::write(&datei, json).map_err(|e| {
        trf!(
            "Die Einstellung ließ sich nicht speichern: {e}",
            "The setting could not be saved: {e}"
        )
    })
}
