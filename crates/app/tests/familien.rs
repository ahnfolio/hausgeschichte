//! Prüfen › Familiennamen.

mod gemeinsam;

use gemeinsam::haselbronn;
use hausgeschichte_app::app::{Message, PruefArt, Workspace};
use hausgeschichte_app::familien::Nachricht;
use iced_test::simulator;

#[test]
fn familienname_in_allen_haeusern() {
    let (_dir, mut app) = haselbronn();
    let (person, nachname, vorname) = {
        let h = app.projekt().unwrap().projekt.haeuser_kurz().unwrap();
        let h = app
            .projekt()
            .unwrap()
            .projekt
            .haus_ansicht(&h[0].nr)
            .unwrap()
            .unwrap();
        let n = h.quellen[0].fundstellen[0].nennungen[0].clone();
        (n.person_id, n.nachname, n.vorname)
    };
    // dieselbe Schreibung mit verdoppeltem letzten Buchstaben
    let anders = format!("{nachname}{}", nachname.chars().last().unwrap());
    app.projekt_mut()
        .unwrap()
        .aendern("Test", |p| p.person_umbenennen(person, &vorname, &anders))
        .unwrap();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    let _ = app.update(Message::PruefArtWaehlen(PruefArt::Familien));
    let _ = app.update(Message::Familien(Nachricht::Suche(anders.clone())));
    let z = &app.projekt().unwrap().familien;
    assert!(z.gewaehlt.contains(&anders) && z.gewaehlt.contains(&nachname));
    let _ = app.update(Message::Familien(Nachricht::Ziel(nachname.clone())));
    {
        let mut ui = simulator(app.view());
        ui.click("1 Person so schreiben").unwrap();
        for m in ui.into_messages().collect::<Vec<_>>() {
            let _ = app.update(m);
        }
    }
    let name = |app: &hausgeschichte_app::app::App| {
        let p = &app.projekt().unwrap().projekt;
        p.person_ansicht(person).unwrap().unwrap().name
    };
    assert_eq!(name(&app), format!("{vorname} {nachname}"));
    let _ = app.update(Message::Rueckgaengig);
    assert_eq!(name(&app), format!("{vorname} {anders}"));
}
