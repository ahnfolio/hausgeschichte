//! Hausgeschichte: Desktop-App für Haus- und Ortsforschung (iced).

#[macro_use]
extern crate sprache;

pub mod aktualisierung;
pub use gestalt::stil;
pub use kern::anzeige;
pub mod anordnung;
pub mod app;
pub mod beispiel;
pub mod datei;
pub mod einstellungsfenster;
pub mod erfassen;
pub mod familien;
pub mod freigabe;
pub mod haeuser;
pub mod hilfe;
pub mod karte;
pub mod ki;
pub mod lesepult;
pub mod mcp;
mod mcp_eintragen;
pub mod menueleiste;
pub mod namen;
pub mod original;
pub mod personen;
pub mod pruefarten;
pub mod pruefen;
pub mod quellen;
pub mod regeln;
pub mod shell;
pub mod start;
pub mod tabelle;
pub mod task;
pub mod titel;
pub mod ui;
pub mod zaehlungen;
pub mod zeichnen;
pub mod zuletzt;
pub mod zurueck;
