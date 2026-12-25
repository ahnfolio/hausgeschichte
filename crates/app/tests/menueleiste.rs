//! Systemmenüleiste (macOS): jeder Eintrag führt zu einer Nachricht der App.

mod gemeinsam;

use hausgeschichte_app::app::{Message, Workspace};
use hausgeschichte_app::menueleiste::{self, IDS};

#[test]
fn jeder_eintrag_hat_eine_nachricht() {
    for id in IDS {
        assert!(menueleiste::nachricht(id).is_some(), "{id}");
    }
    assert!(menueleiste::nachricht("gibt-es-nicht").is_none());
}

#[test]
fn eintraege_fuehren_zur_richtigen_nachricht() {
    assert!(matches!(
        menueleiste::nachricht("rueckgaengig"),
        Some(Message::Rueckgaengig)
    ));
    assert!(matches!(
        menueleiste::nachricht("ansicht-quellen"),
        Some(Message::WorkspaceWaehlen(Workspace::Quellen))
    ));
    assert!(matches!(
        menueleiste::nachricht("fundstelle-neu"),
        Some(Message::FundstelleNeu)
    ));
}

#[test]
fn tab_schliessen_schliesst_das_aktive_projekt() {
    let (_d, mut app) = gemeinsam::haselbronn();
    assert_eq!(app.tabs.len(), 2);
    let _ = app.update(Message::AktivenTabSchliessen);
    assert_eq!(app.tabs.len(), 1);
    let _ = app.update(Message::AktivenTabSchliessen);
    assert_eq!(app.tabs.len(), 1, "der Start-Tab bleibt");
}
