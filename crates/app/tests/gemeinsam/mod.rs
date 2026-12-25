//! Gemeinsame Vorbereitung: ein Projekt mit den fünf Brandkatastern des erfundenen
//! Dorfs Haselbronn (`beispiel/`).

#![allow(dead_code)]

use std::path::PathBuf;

use hausgeschichte_app::app::{App, Message};

pub fn ods() -> Vec<PathBuf> {
    let ordner = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../beispiel");
    let mut d: Vec<PathBuf> = std::fs::read_dir(ordner)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().contains("BVII"))
        .collect();
    d.sort();
    d
}

/// Neues Projekt „Haselbronn“ mit dem Brandkataster-Import, Meldung bereits geschlossen.
pub fn haselbronn() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::mit_zuletzt(Some(dir.path().join("zuletzt.json")));
    let _ = app.update(Message::NeuesProjektGewaehlt(Some(
        dir.path().join("haselbronn.hausgeschichte"),
    )));
    let _ = app.update(Message::VorlageGewaehlt(Some(ods())));
    let _ = app.update(Message::MeldungSchliessen);
    (dir, app)
}
