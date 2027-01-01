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

    // Die Anbindung für KI-Programme folgt der App: Meldungen englisch, Namen bleiben.
    {
        use hausgeschichte_app::mcp::{Quellen, dienen};
        sprache::setzen(Sprache::Deutsch);
        let q = Quellen {
            zuletzt: Some(dir.path().join("zuletzt.json")),
            systemsprache: Some(Sprache::Deutsch),
            ..Default::default()
        };
        let ein = concat!(
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"haus_lesen","arguments":{"projekt":"haselbronn","nummer":"999"}}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":3,"method":"initialize","params":{}}"#,
            "\n",
        );
        let mut aus = Vec::new();
        dienen(&q, ein.as_bytes(), &mut aus).unwrap();
        let aus = String::from_utf8(aus).unwrap();
        for da in [
            "List projects",
            "haus_lesen",
            "No house “999”",
            "Start with projekte_auflisten",
        ] {
            assert!(aus.contains(da), "{da}");
        }
        assert!(!aus.contains("Projekte auflisten"));
        assert_eq!(sprache::aktuell(), Sprache::Englisch);
    }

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
