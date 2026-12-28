//! Rückgängig und Wiederholen über alle Änderungen.

mod gemeinsam;

use gemeinsam::haselbronn;
use hausgeschichte_app::app::{Menue, Message};
use hausgeschichte_app::titel;
use iced_test::simulator;

#[test]
fn als_geprueft_rueckgaengig_und_wiederholen() {
    let (_d, mut app) = haselbronn();
    let n = app.projekt().unwrap().pruefen;
    let _ = app.update(Message::AlsGeprueft);
    assert_eq!(app.projekt().unwrap().pruefen, n - 1);
    assert_eq!(
        app.projekt().unwrap().rueckgaengig_text(),
        Some("Als geprüft markieren")
    );

    let _ = app.update(Message::Rueckgaengig);
    assert_eq!(app.projekt().unwrap().pruefen, n);
    let m = app.meldung.clone().unwrap();
    assert!(!m.fehler);
    assert_eq!(m.text, "Rückgängig: Als geprüft markieren");
    assert_eq!(
        app.projekt().unwrap().wiederholen_text(),
        Some("Als geprüft markieren")
    );

    let _ = app.update(Message::Wiederholen);
    assert_eq!(app.projekt().unwrap().pruefen, n - 1);
    assert_eq!(app.projekt().unwrap().wiederholen_text(), None);
}

#[test]
fn neue_aenderung_verwirft_wiederholen() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::AlsGeprueft);
    let _ = app.update(Message::Rueckgaengig);
    let _ = app.update(Message::AlsGeprueft);
    assert_eq!(app.projekt().unwrap().wiederholen_text(), None);
}

#[test]
fn fehlgeschlagene_aenderung_landet_nicht_im_verlauf() {
    let (_d, mut app) = haselbronn();
    let vorher = app
        .projekt()
        .unwrap()
        .rueckgaengig_text()
        .map(str::to_string);
    let person = app
        .projekt()
        .unwrap()
        .pruef_aktuell
        .as_ref()
        .unwrap()
        .nennungen[0]
        .person_id;
    let _ = app.update(Message::NameFeld {
        person,
        vorname: "Georg".into(),
        nachname: " ".into(),
    });
    let _ = app.update(Message::NameSpeichern(person));
    assert!(app.meldung.clone().unwrap().fehler);
    assert_eq!(
        app.projekt()
            .unwrap()
            .rueckgaengig_text()
            .map(str::to_string),
        vorher
    );
}

#[test]
fn import_laesst_sich_rueckgaengig_machen() {
    let (_d, mut app) = haselbronn();
    assert_eq!(
        app.projekt().unwrap().rueckgaengig_text(),
        Some("Brandkataster importieren")
    );
    let _ = app.update(Message::Rueckgaengig);
    assert!(app.projekt().unwrap().haeuser.is_empty());
}

#[test]
fn ohne_verlauf_passiert_nichts() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::Rueckgaengig);
    let _ = app.update(Message::Rueckgaengig);
    let _ = app.update(Message::Wiederholen);
    let _ = app.update(Message::Wiederholen);
    let _ = app.update(Message::Wiederholen);
    assert!(!app.projekt().unwrap().haeuser.is_empty());
}

#[test]
fn bearbeiten_menue_nennt_den_schritt() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::AlsGeprueft);
    let _ = app.update(Message::MenueUmschalten(Menue::Bearbeiten));
    let mut ui = simulator(app.view());
    assert_eq!(
        titel::verlauf_tipp("Rückgängig", Some("Als geprüft markieren"), "Strg+Z"),
        "Rückgängig: Als geprüft markieren (Strg+Z)"
    );
    ui.click("Rückgängig").unwrap();
    assert!(
        ui.into_messages()
            .any(|m| matches!(m, Message::Rueckgaengig))
    );
}

#[test]
fn bei_offener_maske_nimmt_rueckgaengig_nichts_zurueck() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::AlsGeprueft);
    let n = app.projekt().unwrap().pruefen;
    let _ = app.update(Message::FundstelleNeu);
    let _ = app.update(Message::Rueckgaengig);
    let p = app.projekt().unwrap();
    assert_eq!(p.pruefen, n, "nichts zurückgenommen");
    assert!(p.erfassung.is_some(), "Maske bleibt offen");
    assert_eq!(p.rueckgaengig_text(), Some("Als geprüft markieren"));
    assert!(
        app.meldung
            .clone()
            .unwrap()
            .text
            .contains("speichern oder abbrechen")
    );

    let _ = app.update(Message::ErfAbbrechen);
    let _ = app.update(Message::WorkspaceWaehlen(
        hausgeschichte_app::app::Workspace::Quellen,
    ));
    let _ = app.update(Message::QuelleBearbeiten);
    let _ = app.update(Message::Rueckgaengig);
    assert_eq!(app.projekt().unwrap().pruefen, n);
}
