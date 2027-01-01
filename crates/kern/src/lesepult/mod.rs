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
mod projektdatei;
mod projekte;
#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod umzug_tests;
mod zeilen;

pub use abgleich::{Bericht, Zuordnung, datum_anzeige};
pub(crate) use abgleich::{haeuser_der_nennungen, uebernehmen_in};
pub use ausleihe::{Aenderung, Rueckgabe, Umgezogen};
pub use datei::{Lesefehler, Uebergabe, gehoert_zu, lesen, pruefsumme, uebergabedateien};
pub(crate) use fragen::beantworten_in;
pub use fragen::{Antwort, Frage, FrageArt};
pub(crate) use projekte::entfernen_in;
pub use projekte::{BandVorschau, Entfernt, Lage, LesepultProjekt, Vorschau, ZaehlungVorschau};
pub use zeilen::EigeneAngabe;
pub(crate) use zeilen::angaben_aus;
