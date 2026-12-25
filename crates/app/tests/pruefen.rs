//! Aufgabe 8: Workspace Prüfen.

mod gemeinsam;

use gemeinsam::haselbronn;
use hausgeschichte_app::app::{App, Message, Workspace};
use hausgeschichte_app::pruefen::pruefgrund_zeile;
use iced_test::simulator;

fn pruefen_b4() -> (tempfile::TempDir, App) {
    let (d, mut app) = haselbronn();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    let b4 = app
        .projekt()
        .unwrap()
        .quellen
        .iter()
        .find(|q| q.titel == "Brandkataster B VII 4")
        .unwrap()
        .id;
    let _ = app.update(Message::PruefenQuelle(Some(b4)));
    (d, app)
}

fn aktuell(app: &App) -> &kern::FundstelleDetail {
    app.projekt()
        .unwrap()
        .pruef_aktuell
        .as_ref()
        .expect("aktuelle Fundstelle")
}

#[test]
fn erste_und_zweite_fundstelle() {
    let (_d, mut app) = pruefen_b4();
    assert_eq!(aktuell(&app).angabe, "Nr. 1, fortl. Nr. 1");
    assert_eq!(app.projekt().unwrap().pruef_liste.len(), 26);
    let _ = app.update(Message::PruefenWeiter);
    assert_eq!(aktuell(&app).angabe, "Nr. 3, fortl. Nr. 2");
    {
        let mut ui = simulator(app.view());
        for text in [
            "Prüfgrund 1 von 2",
            "Vor- und Nachname vertauscht?",
            "Als geprüft markieren und weiter",
            "Überspringen",
        ] {
            assert!(ui.find(text).is_ok(), "„{text}“ fehlt");
        }
    }
    let _ = app.update(Message::GrundWeiter);
    let mut ui = simulator(app.view());
    assert!(ui.find("Prüfgrund 2 von 2").is_ok());
}

#[test]
fn zeile_zum_pruefgrund() {
    let (_d, mut app) = pruefen_b4();
    let _ = app.update(Message::PruefenWeiter);
    let f = aktuell(&app);
    let i = pruefgrund_zeile(
        &f.original,
        "Vor- und Nachname vertauscht? („Mohrenweiser Andreas Müller“)",
    )
    .unwrap();
    assert!(f.original[i].contains("Mohrenweiser Andreas Müller"));
    let j = pruefgrund_zeile(&f.original, "Zeile nicht zugeordnet: Steinmühle").unwrap();
    assert!(f.original[j].ends_with("Steinmühle"));
    assert_eq!(
        pruefgrund_zeile(&f.original, "zwei Werte in einer Zelle"),
        None
    );
}

#[test]
fn vertauschen_korrigiert_den_namen() {
    let (_d, mut app) = pruefen_b4();
    let _ = app.update(Message::PruefenWeiter);
    let person = aktuell(&app)
        .nennungen
        .iter()
        .find(|n| n.vorname == "Mohrenweiser")
        .unwrap()
        .person_id;
    let _ = app.update(Message::Vertauschen(person));
    let n = aktuell(&app)
        .nennungen
        .iter()
        .find(|n| n.person_id == person)
        .unwrap()
        .clone();
    assert_eq!(
        (n.vorname.as_str(), n.nachname.as_str()),
        ("Andreas", "Mohrenweiser")
    );
}

#[test]
fn name_bearbeiten_und_speichern() {
    let (_d, mut app) = pruefen_b4();
    let person = aktuell(&app).nennungen[0].person_id;
    let _ = app.update(Message::NameFeld {
        person,
        vorname: "Anton".into(),
        nachname: "Günther".into(),
    });
    let _ = app.update(Message::NameSpeichern(person));
    assert_eq!(aktuell(&app).nennungen[0].name(), "Anton Günther");
}

#[test]
fn als_geprueft_markieren_springt_weiter() {
    let (_d, mut app) = pruefen_b4();
    let vorher = app.projekt().unwrap().pruefen;
    let _ = app.update(Message::AlsGeprueft);
    let p = app.projekt().unwrap();
    assert_eq!(p.pruefen, vorher - 1);
    assert_eq!(p.pruef_liste.len(), 25);
    assert_eq!(aktuell(&app).angabe, "Nr. 3, fortl. Nr. 2");
}
