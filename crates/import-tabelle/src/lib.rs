//! Allgemeiner Import von Tabellen: lesen, Spalten zuordnen, Einträge bilden, speichern.

#[macro_use]
extern crate sprache;

pub mod eintraege;
pub mod lesen;
pub mod speichern;

pub use import_brandkataster::import::{Gelesenes, vorbereiten};

/// Sind das Abschriften der Zellinger Brandkataster (B VII 1–5)? Dann liest sie der eigene Leser.
pub fn brandkataster(dateien: &[std::path::PathBuf]) -> bool {
    !dateien.is_empty()
        && dateien.iter().all(|p| {
            p.file_name().is_some_and(|n| {
                import_brandkataster::layout::Buch::aus_dateiname(&n.to_string_lossy()).is_some()
            })
        })
}

pub use eintraege::{
    Beginn, Eintrag, Nennung, STANDARD_ROLLE, Spalte, Zuordnung, buchstabe, eintraege,
    eintraege_mit, neuer_eintrag, vorschlag,
};
pub use lesen::{Tabelle, TabellenZeile, lesen};
pub use speichern::{QUELLENTYP, Zaehler, speichern, speichern_in};
