//! Prüfen › Ähnliche Namen: zusammenführen oder als verschieden markieren.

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

fn namen() -> (tempfile::TempDir, App, usize) {
    let (d, mut app) = haselbronn();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    klick(&mut app, "Ähnliche Namen");
    let p = app.projekt().unwrap();
    assert_eq!(p.pruef_art, PruefArt::Namen);
    let n = p.namens_gruppen.len();
    assert!(n > 30, "Haselbronn hat viele ähnliche Schreibungen: {n}");
    (d, app, n)
}

#[test]
fn zusammenfuehren_unter_gewaehltem_namen() {
    let (_d, mut app, n) = namen();
    let g = app.projekt().unwrap().namens_gruppen[0].clone();
    {
        let mut ui = simulator(app.view());
        assert!(ui.find("Dieselbe Person?").is_ok());
        assert!(ui.find(g.personen[1].name.as_str()).is_ok());
    }
    let behalten = g.personen[1].id;
    let _ = app.update(Message::NamenBehalten(behalten));
    let p = app.projekt().unwrap();
    assert_eq!(p.namens_gruppen.len(), n - 1);
    assert_eq!(p.rueckgaengig_text(), Some("Personen zusammenführen"));
    let _ = app.update(Message::Rueckgaengig);
    assert_eq!(app.projekt().unwrap().namens_gruppen.len(), n);
}

#[test]
fn klick_auf_zusammenfuehren() {
    let (_d, mut app, n) = namen();
    klick(&mut app, "Zusammenführen unter diesem Namen");
    assert_eq!(app.projekt().unwrap().namens_gruppen.len(), n - 1);
}

#[test]
fn verschiedene_personen() {
    let (_d, mut app, n) = namen();
    klick(&mut app, "Verschiedene Personen");
    let p = app.projekt().unwrap();
    assert_eq!(p.namens_gruppen.len(), n - 1);
    assert_eq!(p.rueckgaengig_text(), Some("Als verschieden markieren"));
}

#[test]
fn zurueck_zu_den_fundstellen() {
    let (_d, mut app, _) = namen();
    klick(&mut app, "Fundstellen");
    assert_eq!(app.projekt().unwrap().pruef_art, PruefArt::Fundstellen);
}
