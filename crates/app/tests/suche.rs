//! Aufgabe 9: Suche und Karte-Hinweis.

mod gemeinsam;

use gemeinsam::haselbronn;
use hausgeschichte_app::app::{Message, Workspace};
use iced_test::simulator;
use kern::TrefferArt;

#[test]
fn teilnummer_findet_haus() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::Suche("101 1/2".into()));
    let t = &app.projekt().unwrap().treffer;
    assert_eq!(t[0].art, TrefferArt::Haus);
    assert_eq!(t[0].haus, "101 ½");
    let _ = app.update(Message::SucheAbschicken);
    let p = app.projekt().unwrap();
    assert_eq!(p.haus.as_ref().unwrap().nr, "101 ½");
    assert!(
        p.suche.is_empty() && p.treffer.is_empty(),
        "Suche wird nach dem Öffnen geleert"
    );
}

#[test]
fn umlaute_ohne_gross_klein() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::Suche("steinhübel".into()));
    let t = &app.projekt().unwrap().treffer;
    assert!(!t.is_empty());
    assert!(
        t.iter()
            .all(|x| x.art == TrefferArt::Person && x.text.contains("Steinhübel")),
        "{t:?}"
    );
    let mut ui = simulator(app.view());
    assert!(
        ui.find(t[0].text.as_str()).is_ok(),
        "Trefferliste wird angezeigt"
    );
}

#[test]
fn treffer_anklicken_oeffnet_haus() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::Suche("Grasmück".into()));
    let haus = app.projekt().unwrap().treffer[0].haus.clone();
    let _ = app.update(Message::TrefferOeffnen(haus.clone()));
    assert_eq!(app.projekt().unwrap().haus.as_ref().unwrap().nr, haus);
}

#[test]
fn leere_suche() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::Suche("   ".into()));
    assert!(app.projekt().unwrap().treffer.is_empty());
    let _ = app.update(Message::SucheAbschicken);
    assert!(app.meldung.is_none());
}

#[test]
fn karte_zeigt_hinweis() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Karte));
    let mut ui = simulator(app.view());
    assert!(ui.find("Noch keine Karte").is_ok());
}

#[test]
fn treffer_im_wortlaut_oeffnet_die_fundstelle() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::Suche("scheuer".into()));
    let t = app.projekt().unwrap().treffer[0].clone();
    assert_eq!(t.art, TrefferArt::Fundstelle);
    let _ = app.update(Message::SucheAbschicken);
    let p = app.projekt().unwrap();
    assert!(p.suche.is_empty() && p.treffer.is_empty());
    assert_eq!(p.workspace, Workspace::Quellen);
}
