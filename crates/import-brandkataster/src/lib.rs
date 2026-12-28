//! Import der Brandkataster-Abschriften (B VII 1–5) in eine Projektdatei.

#[macro_use]
extern crate sprache;

pub mod bloecke;
pub mod deutung;
pub mod import;
pub mod layout;
pub mod namen;
pub mod ods;
pub mod wortlisten;

/// Fehler beim Import. Die Meldung nennt immer die betroffene Datei.
#[derive(Debug, thiserror::Error)]
pub enum ImportFehler {
    #[error("{datei}: {grund}")]
    Datei { datei: String, grund: String },
    #[error("{0}")]
    Allgemein(String),
    #[error(transparent)]
    Kern(#[from] kern::Fehler),
}

impl ImportFehler {
    pub(crate) fn datei(pfad: &std::path::Path, grund: impl std::fmt::Display) -> Self {
        let datei = pfad.file_name().map_or_else(
            || pfad.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        ImportFehler::Datei {
            datei,
            grund: grund.to_string(),
        }
    }
}
