//! Einlesen der Übergabedatei aus dem Lesepult (`lesepult-aufbereitung/1` und `/2`).
//!
//! Entwurf: `docs/superpowers/specs/2026-12-27-lesepult-einlesen-design.md`. Verglichen werden
//! immer drei Stände: der zuletzt übernommene (`stand`), der heutige hier und die neue Datei.
//! Was hier von Hand geändert wurde, überschreibt keine Übernahme.

mod abgleich;
#[cfg(test)]
mod arten_tests;
mod ausleihe;
mod datei;
mod fragen;
mod projekte;
#[cfg(test)]
pub(crate) mod tests;
mod zeilen;

pub(crate) use abgleich::haeuser_der_nennungen;
pub use abgleich::{Bericht, Zuordnung};
pub use ausleihe::{Aenderung, Ausgeliehen, Rueckgabe};
pub use datei::{Lesefehler, Uebergabe, gehoert_zu, lesen, pruefsumme, uebergabedateien};
pub use fragen::{Antwort, Frage, FrageArt};
pub use projekte::{BandVorschau, Entfernt, Lage, LesepultProjekt, Vorschau, ZaehlungVorschau};
pub use zeilen::EigeneAngabe;
pub(crate) use zeilen::angaben_aus;
