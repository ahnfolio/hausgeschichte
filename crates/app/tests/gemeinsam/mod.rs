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

/// Inhalt einer Übergabe im Format 2, vom Code des Lesepults geschrieben: Taufe und
/// Brandkataster zu einem Haus, das hier „102“ heißt. Das Haus der Taufe ist vermutet.
pub fn brandkataster(ziel: &str) -> serde_json::Value {
    let text = include_str!("../../../kern/tests/daten/lesepult-arten-2.aufbereitung.json");
    let mut d: serde_json::Value = serde_json::from_str(text).unwrap();
    let mut i = d["inhalt"].take();
    i["ziel"] = ziel.into();
    i["zaehlungen"][0]["name"] = "Hausnummern".into();
    for e in i["eintraege"].as_array_mut().unwrap() {
        e["haus"]["nummer"] = "102".into();
        e["haus"]["zaehlung"] = "Hausnummern".into();
    }
    i["eintraege"][0]["haus"]["vermutet"] = true.into();
    i
}
