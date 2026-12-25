//! Aufgabe 7: Workspace Quellen.

mod gemeinsam;

use gemeinsam::haselbronn;
use hausgeschichte_app::app::{App, Message, QuellenFeld, Workspace};
use iced_test::simulator;

fn quellen() -> (tempfile::TempDir, App) {
    let (d, mut app) = haselbronn();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Quellen));
    (d, app)
}

fn b4(app: &App) -> i64 {
    app.projekt()
        .unwrap()
        .quellen
        .iter()
        .find(|q| q.titel == "Brandkataster B VII 4")
        .unwrap()
        .id
}

#[test]
fn liste_mit_zahlen() {
    let (_d, mut app) = quellen();
    let id = b4(&app);
    let _ = app.update(Message::QuelleWaehlen(id));
    let mut ui = simulator(app.view());
    for text in [
        "Brandkataster B VII 1",
        "Brandkataster B VII 4",
        "163 Fundstellen, 26 zu prüfen",
        "Angaben bearbeiten",
        "Gemeindearchiv Zellingen",
        "Nr. 102, fortl. Nr. 104",
    ] {
        assert!(ui.find(text).is_ok(), "„{text}“ fehlt");
    }
}

#[test]
fn erste_quelle_ist_vorgewaehlt() {
    let (_d, app) = quellen();
    let p = app.projekt().unwrap();
    assert_eq!(p.quelle_gewaehlt, Some(p.quellen[0].id));
    assert_eq!(p.fundstellen.len(), 170);
}

#[test]
fn filter_zu_pruefen() {
    let (_d, mut app) = quellen();
    let id = b4(&app);
    let _ = app.update(Message::QuelleWaehlen(id));
    let _ = app.update(Message::FundstellenFilter(true));
    assert_eq!(app.projekt().unwrap().fundstellen.len(), 26);
    assert!(app.projekt().unwrap().fundstellen.iter().all(|f| f.pruefen));
}

#[test]
fn angaben_bearbeiten_und_speichern() {
    let (_d, mut app) = quellen();
    let id = b4(&app);
    let _ = app.update(Message::QuelleWaehlen(id));
    let _ = app.update(Message::QuelleBearbeiten);
    assert!(app.projekt().unwrap().quelle_entwurf.is_some());
    let _ = app.update(Message::QuelleFeld(
        QuellenFeld::Titel,
        "Brandkataster B VII 4 (Abschrift)".into(),
    ));
    let _ = app.update(Message::QuelleSpeichern);
    let p = app.projekt().unwrap();
    assert!(p.quelle_entwurf.is_none());
    assert!(
        p.quellen
            .iter()
            .any(|q| q.titel == "Brandkataster B VII 4 (Abschrift)")
    );
}

#[test]
fn ungueltiges_jahr_wird_nicht_gespeichert() {
    let (_d, mut app) = quellen();
    let id = b4(&app);
    let _ = app.update(Message::QuelleWaehlen(id));
    let _ = app.update(Message::QuelleBearbeiten);
    let _ = app.update(Message::QuelleFeld(
        QuellenFeld::Von,
        "achtzehnhundert".into(),
    ));
    let _ = app.update(Message::QuelleSpeichern);
    let m = app.meldung.clone().expect("Meldung");
    assert!(m.fehler && m.text.contains("Jahr"), "{}", m.text);
    assert!(
        app.projekt().unwrap().quelle_entwurf.is_some(),
        "Entwurf bleibt offen"
    );
    let _ = app.update(Message::QuelleAbbrechen);
    let p = app.projekt().unwrap();
    assert!(p.quelle_entwurf.is_none());
    assert_eq!(
        p.quellen.iter().find(|q| q.id == id).unwrap().von,
        Some(1817)
    );
}
