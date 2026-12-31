//! „Beispiel öffnen“: das erfundene Dorf Haselbronn als gefülltes Projekt.
//!
//! Das Beispiel steckt im Programm. Gearbeitet wird immer in einer Kopie, die eine gewöhnliche
//! Projektdatei ist. Gibt es sie schon, wird sie geöffnet und nie überschrieben.

use std::io::Write;
use std::path::{Path, PathBuf};

/// Gebaut mit `beispiel/projekt.sh`.
const INHALT: &[u8] = include_bytes!("../../../beispiel/Haselbronn.hausgeschichte");
const NAME: &str = "Beispiel Haselbronn.hausgeschichte";

/// Die Kopie, in der gearbeitet wird.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kopie {
    pub pfad: PathBuf,
    /// Gerade angelegt; sonst die von früher, mit allen Änderungen.
    pub neu: bool,
}

/// Wo die Kopie liegen kann, der erste mögliche Ordner gilt: `Dokumente/Hausgeschichte`, sonst
/// der Datenordner des Systems (macOS kann den Zugriff auf „Dokumente“ verweigern).
pub fn ordner() -> Vec<PathBuf> {
    [dirs::document_dir(), dirs::data_local_dir()]
        .into_iter()
        .flatten()
        .map(|d| d.join(crate::zuletzt::ORDNER))
        .collect()
}

/// Findet die Kopie oder legt sie an.
pub fn kopie(ordner: &[PathBuf]) -> Result<Kopie, String> {
    if let Some(pfad) = ordner.iter().map(|o| o.join(NAME)).find(|p| p.exists()) {
        return Ok(Kopie { pfad, neu: false });
    }
    let mut grund = tr!("Es gibt keinen Ordner dafür.", "There is no folder for it.").to_owned();
    for o in ordner {
        match anlegen(o) {
            Ok(pfad) => return Ok(Kopie { pfad, neu: true }),
            Err(e) => grund = format!("{}: {e}", o.display()),
        }
    }
    Err(trf!(
        "Das Beispiel ließ sich nicht anlegen. {grund}",
        "The example could not be created. {grund}"
    ))
}

fn anlegen(ordner: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(ordner)?;
    let pfad = ordner.join(NAME);
    // nur neu: Was inzwischen dort liegt, bleibt
    let mut datei = std::fs::File::create_new(&pfad)?;
    if let Err(e) = datei.write_all(INHALT).and_then(|()| datei.sync_all()) {
        drop(datei);
        let _ = std::fs::remove_file(&pfad);
        return Err(e);
    }
    Ok(pfad)
}
