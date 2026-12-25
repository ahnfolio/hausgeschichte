//! Zuordnungsregeln in der App: Regelliste, „Regel anwenden“ bei „Zeile nicht zugeordnet“
//! und die Besitzerfolge mit gemeinsamen Besitzern als einer Stufe.

mod gemeinsam;

use gemeinsam::haselbronn;
use hausgeschichte_app::app::{App, Message, PruefArt, Workspace};
use iced_test::simulator;

fn klick(app: &mut App, text: &str) {
    let n: Vec<Message> = {
        let mut ui = simulator(app.view());
        ui.click(text).unwrap_or_else(|e| panic!("{text}: {e:?}"));
        ui.into_messages().collect()
    };
    for m in n {
        let _ = app.update(m);
    }
}

fn sichtbar(app: &App, text: &str) -> bool {
    let mut ui = simulator(app.view());
    ui.find(text).is_ok()
}

#[test]
fn regelliste_bearbeiten() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    klick(&mut app, "Regeln");
    assert_eq!(app.projekt().unwrap().pruef_art, PruefArt::Regeln);
    for t in [
        "Zuordnungsregeln",
        "nun",
        "Nachfolger (ohne Jahr)",
        "gemeinsame Besitzer",
        "Regeln anwenden",
    ] {
        assert!(sichtbar(&app, t), "„{t}“ fehlt");
    }
    let n = app.projekt().unwrap().regeln.len();
    let _ = app.update(Message::RegelMuster("Wittib Erben".into()));
    let _ = app.update(Message::RegelBedeutung(kern::Bedeutung::Erben));
    klick(&mut app, "Regel hinzufügen");
    let p = app.projekt().unwrap();
    assert_eq!(p.regeln.len(), n + 1);
    assert_eq!(p.rueckgaengig_text(), Some("Regel anlegen"));
    let id = p.regeln.last().unwrap().id;
    let _ = app.update(Message::RegelLoeschen(id));
    assert_eq!(app.projekt().unwrap().regeln.len(), n);
    let _ = app.update(Message::Rueckgaengig);
    assert_eq!(app.projekt().unwrap().regeln.len(), n + 1);
    // auf eine frische Datei angewandt, ändert nichts mehr: der Import kannte die Regeln schon
    let _ = app.update(Message::RegelnAnwenden);
    let m = app.meldung.clone().unwrap();
    assert!(!m.fehler, "{}", m.text);
    assert!(m.text.contains("Regeln angewandt"), "{}", m.text);
}

#[test]
fn haus_108_mit_gemeinsamen_besitzern() {
    let (_d, mut app) = haselbronn();
    app.haus_oeffnen("108");
    for t in [
        "Joseph Hollerbach",
        "und",
        "Joseph Pfannkuch",
        "nun",
        "Adam Silberhorn",
        "Nachfolger, ohne Jahr",
    ] {
        assert!(sichtbar(&app, t), "„{t}“ fehlt");
    }
}
