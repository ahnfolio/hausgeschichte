//! Umschalten der Oberfläche auf Englisch. In einer eigenen Datei, weil die Sprache für das
//! ganze Programm gilt: Die übrigen Tests laufen auf Deutsch.

mod gemeinsam;

use hausgeschichte_app::aktualisierung::einstellungen::{SprachWahl, laden};
use hausgeschichte_app::app::{Menue, Message, Workspace};
use iced_test::simulator;
use sprache::Sprache;

/// Ein Test für den ganzen Ablauf, damit sich nichts in die Quere kommt.
#[test]
fn umschalten_wirkt_sofort_und_bleibt() {
    let (dir, mut app) = gemeinsam::haselbronn();
    let _ = app.update(Message::EinstellungenZeigen);
    assert!(simulator(app.view()).find("Sprache / Language").is_ok());

    let _ = app.update(Message::SpracheGewaehlt(SprachWahl::Englisch));
    // Der Dialog bleibt offen und spricht sofort Englisch.
    assert!(simulator(app.view()).find("Check for new versions").is_ok());
    let _ = app.update(Message::DialogSchliessen);
    let _ = app.update(Message::MenueUmschalten(Menue::Hilfe));
    {
        let mut u = simulator(app.view());
        for da in ["Edit", "Keyboard shortcuts", "About Hausgeschichte"] {
            assert!(u.find(da).is_ok(), "{da}");
        }
        assert!(u.find("Bearbeiten").is_err());
    }
    let _ = app.update(Message::MenueUmschalten(Menue::Hilfe));
    let _ = app.update(Message::DateiAnsicht);
    assert!(simulator(app.view()).find("Open example").is_ok());
    let _ = app.update(Message::ZurueckZumProjekt);
    let datei = dir.path().join("einstellungen.json");
    assert_eq!(laden(&datei).unwrap().sprache, SprachWahl::Englisch);

    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    assert!(simulator(app.view()).find("Source entries").is_ok());

    // „Wie das System“ folgt dem Rechner.
    let _ = app.update(Message::SpracheGewaehlt(SprachWahl::System));
    assert_eq!(sprache::aktuell(), Sprache::Deutsch);
    app.systemsprache = Sprache::Englisch;
    let _ = app.update(Message::SpracheGewaehlt(SprachWahl::System));
    assert_eq!(sprache::aktuell(), Sprache::Englisch);

    // Eine unlesbare Datei wird nicht überschrieben, die Wahl gilt trotzdem.
    app.aktualisierung.kaputt = Some("Test".into());
    let _ = app.update(Message::SpracheGewaehlt(SprachWahl::Deutsch));
    assert_eq!(sprache::aktuell(), Sprache::Deutsch);
    assert_eq!(laden(&datei).unwrap().sprache, SprachWahl::System);
    assert!(app.meldung.is_some());
}
