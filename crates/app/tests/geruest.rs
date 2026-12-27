//! Aufgabe 3: Gerüst, Bedienleiste, Datei-Ansicht.

use hausgeschichte_app::app::{App, Dialog, Message, Tab, Workspace};
use hausgeschichte_app::zuletzt;
use hausgeschichte_app::{hilfe, menueleiste, titel};
use iced_test::simulator;

mod gemeinsam;

fn leere_app() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let app = App::mit_zuletzt(Some(dir.path().join("zuletzt.json")));
    (dir, app)
}

#[test]
fn neue_app_hat_nur_start() {
    let (_d, app) = leere_app();
    assert_eq!(app.tabs.len(), 1);
    assert!(matches!(app.tabs[0], Tab::Start));
    assert_eq!(app.aktiv, 0);
}

#[test]
fn workspace_ohne_projekt_aendert_nichts() {
    let (_d, mut app) = leere_app();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    assert_eq!(app.tabs.len(), 1);
    assert_eq!(app.aktiv, 0);
}

#[test]
fn zuletzt_merken() {
    let dir = tempfile::tempdir().unwrap();
    let datei = dir.path().join("z.json");
    assert!(zuletzt::laden(&datei).is_empty());
    for i in 0..14 {
        zuletzt::merken(&datei, &dir.path().join(format!("p{i}.hausgeschichte")));
    }
    zuletzt::merken(&datei, &dir.path().join("p5.hausgeschichte"));
    let liste = zuletzt::laden(&datei);
    assert_eq!(liste.len(), 12);
    assert_eq!(liste[0], dir.path().join("p5.hausgeschichte"));
    assert_eq!(
        liste
            .iter()
            .filter(|p| p.ends_with("p5.hausgeschichte"))
            .count(),
        1
    );
    assert_eq!(liste[1], dir.path().join("p13.hausgeschichte"));
}

#[test]
fn start_ansicht_zeigt_neu_oeffnen_zuletzt() {
    let (_d, app) = leere_app();
    let mut ui = simulator(app.view());
    for text in [
        "Neues Projekt …",
        "Öffnen …",
        "Neu aus einer Tabelle …",
        "Einstellungen …",
        "Zuletzt geöffnet",
        "Datei",
        "Bearbeiten",
        "Ansicht",
        "Hilfe",
        "Start",
    ] {
        assert!(ui.find(text).is_ok(), "„{text}“ fehlt");
    }
}

#[test]
fn projektkarte_zeigt_den_umfang() {
    let (_d, mut app) = gemeinsam::haselbronn();
    let _ = app.update(Message::DateiAnsicht);
    let mut ui = simulator(app.view());
    for text in ["Häuser", "Quellen", "zu prüfen", "Zuletzt geöffnet"] {
        assert!(ui.find(text).is_ok(), "„{text}“ fehlt");
    }
    // Suche und „n zu prüfen“ gehören zur Projektansicht.
    assert!(ui.find(titel::SUCHFELD).is_err());
}

#[test]
fn einstellungen_und_tastenkuerzel() {
    let (_d, mut app) = leere_app();
    let _ = app.update(Message::EinstellungenZeigen);
    assert!(simulator(app.view()).find("Sprache / Language").is_ok());
    let _ = app.update(Message::MenueSchliessen);
    assert_eq!(app.dialog, None, "Esc schließt den Dialog");

    let _ = app.update(Message::TastenkuerzelZeigen);
    assert_eq!(app.dialog, Some(Dialog::Tastenkuerzel));
    for (taste, bedeutung) in hilfe::KUERZEL {
        let mut ui = simulator(app.view());
        assert!(ui.find(taste.t()).is_ok(), "{}", taste.t());
        assert!(ui.find(bedeutung.t()).is_ok(), "{}", bedeutung.t());
    }
    // Ein Kürzel, das die Ansicht wechselt, schließt den Dialog.
    let _ = app.update(Message::NeuesProjekt);
    assert_eq!(app.dialog, None);
}

#[test]
fn jeder_menueeintrag_hat_eine_nachricht() {
    for id in menueleiste::IDS {
        assert!(menueleiste::nachricht(id).is_some(), "{id}");
    }
}

/// Suche und „n zu prüfen“ bleiben auch im schmalsten Fenster (800) erreichbar.
#[test]
fn titelzeile_im_schmalen_fenster() {
    let (_d, mut app) = gemeinsam::haselbronn();
    for ws in Workspace::ALLE {
        let _ = app.update(Message::WorkspaceWaehlen(ws));
        for breite in [800.0, 1024.0, 1440.0] {
            let mut ui =
                iced_test::Simulator::with_size(Default::default(), (breite, 600.0), app.view());
            for id in [titel::SUCHFELD, titel::ZU_PRUEFEN, titel::TAB_AKTIV] {
                let da = ui
                    .find(id.clone())
                    .unwrap_or_else(|_| panic!("{id:?} {breite}"));
                let r = da.visible_bounds().expect("sichtbar");
                assert!(r.x + r.width <= breite, "{id:?} ragt bei {breite} hinaus");
            }
        }
    }
}
