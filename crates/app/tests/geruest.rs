//! Aufgabe 3: Gerüst, Bedienleiste, Datei-Ansicht.

use hausgeschichte_app::app::{App, Message, Tab, Workspace};
use hausgeschichte_app::zuletzt;
use iced_test::simulator;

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
        "Neues Projekt",
        "Öffnen …",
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
