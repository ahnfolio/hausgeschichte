//! Beim Prüfen berichtigen: Fundstelle in der Maske ändern und als geprüft markieren.

mod gemeinsam;

use gemeinsam::haselbronn;
use hausgeschichte_app::app::{Message, Workspace, ZeilenFeld};
use iced_test::simulator;

fn klick(app: &mut hausgeschichte_app::app::App, text: &str) {
    let n: Vec<Message> = {
        let mut ui = simulator(app.view());
        ui.click(text).unwrap_or_else(|e| panic!("{text}: {e:?}"));
        ui.into_messages().collect()
    };
    for m in n {
        let _ = app.update(m);
    }
}

#[test]
fn berichtigen_und_als_geprueft_markieren() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    let n = app.projekt().unwrap().pruefen;
    let id = app.projekt().unwrap().pruef_aktuell.as_ref().unwrap().id;
    klick(&mut app, "Fundstelle berichtigen …");
    let e = app
        .projekt()
        .unwrap()
        .erfassung
        .as_ref()
        .expect("Maske offen");
    assert_eq!(e.id, Some(id));
    assert!(e.aus_pruefen);
    assert!(!e.pruefgruende.is_empty(), "Prüfgründe in der Maske");
    {
        let mut ui = simulator(app.view());
        assert!(
            ui.find(e.pruefgruende[0].as_str()).is_ok(),
            "Prüfgrund sichtbar"
        );
    }
    let _ = app.update(Message::ErfZeile(0, ZeilenFeld::Beruf, "Häcker".into()));
    klick(&mut app, "Speichern und als geprüft markieren");

    let p = app.projekt().unwrap();
    assert!(p.erfassung.is_none());
    assert_eq!(p.workspace, Workspace::Pruefen, "zurück in der Prüfliste");
    assert_eq!(p.pruefen, n - 1);
    assert_ne!(
        p.pruef_aktuell.as_ref().map(|f| f.id),
        Some(id),
        "weiter zur nächsten"
    );
    assert_eq!(p.rueckgaengig_text(), Some("Fundstelle berichtigen"));
    let f = p.projekt.fundstelle(id).unwrap().unwrap();
    assert!(!f.status_pruefen);
    assert_eq!(f.nennungen[0].beruf.as_deref(), Some("Häcker"));

    let _ = app.update(Message::Rueckgaengig);
    assert_eq!(app.projekt().unwrap().pruefen, n, "ein Schritt zurück");
}

#[test]
fn nur_speichern_laesst_die_stelle_offen() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    let n = app.projekt().unwrap().pruefen;
    let id = app.projekt().unwrap().pruef_aktuell.as_ref().unwrap().id;
    let _ = app.update(Message::PruefenBerichtigen);
    let _ = app.update(Message::ErfSpeichern);
    let p = app.projekt().unwrap();
    assert_eq!(p.workspace, Workspace::Pruefen);
    assert_eq!(p.pruefen, n);
    assert_eq!(
        p.pruef_aktuell.as_ref().map(|f| f.id),
        Some(id),
        "bleibt bei der Stelle"
    );
}
