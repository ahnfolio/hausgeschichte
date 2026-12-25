//! Issue #6 in den Prüfansichten: Zeitraum je Person, Original einblenden, Fundstelle und
//! Quelle öffnen, Personenkarten ohne doppelten Abschnitt, Abschrift einer Quelle.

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
fn aehnliche_namen_mit_zeitraum_und_original() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    let _ = app.update(Message::PruefArtWaehlen(PruefArt::Namen));
    let g = app.projekt().unwrap().namens_gruppen[0].clone();
    let z = g.personen[0].zeitraum.expect("Zeitraum").als_text();
    assert!(sichtbar(&app, z.as_str()), "Zeitraum „{z}“ fehlt");
    let n = &g.personen[0].nennungen[0];
    klick(&mut app, "Original");
    assert!(
        app.projekt()
            .unwrap()
            .originale
            .contains_key(&n.fundstelle_id)
    );
    assert!(sichtbar(&app, "Original ausblenden"));
    klick(&mut app, "Original ausblenden");
    assert!(app.projekt().unwrap().originale.is_empty());
    klick(&mut app, "Quelle öffnen");
    let p = app.projekt().unwrap();
    assert_eq!(p.workspace, Workspace::Quellen);
    assert_eq!(p.quelle_gewaehlt, Some(n.quelle_id));
    assert_eq!(p.fundstelle_markiert, Some(n.fundstelle_id));
    // Fundstelle öffnen: die Maske, danach zurück in die Prüfansicht
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    klick(&mut app, "Fundstelle öffnen");
    assert!(app.projekt().unwrap().erfassung.is_some());
    let _ = app.update(Message::ErfAbbrechen);
}

#[test]
fn personenkarte_ohne_doppelten_abschnitt() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    let _ = app.update(Message::PruefArtWaehlen(PruefArt::Personen));
    assert!(!sichtbar(&app, "Nennungen nach Haus"));
    for t in [
        "Zeitraum",
        "Original",
        "Fundstelle öffnen",
        "Quelle öffnen",
        "Alt → Jung",
    ] {
        assert!(sichtbar(&app, t), "„{t}“ fehlt");
    }
}

#[test]
fn abschrift_markieren() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    let _ = app.update(Message::PruefArtWaehlen(PruefArt::Namen));
    let vorher = app.projekt().unwrap().namens_gruppen.len();
    let (b1, b2) = {
        let q = &app.projekt().unwrap().quellen;
        let id = |s: &str| {
            q.iter()
                .find(|x| x.signatur.as_deref() == Some(s))
                .unwrap()
                .id
        };
        (id("B VII 1"), id("B VII 2"))
    };
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Quellen));
    let _ = app.update(Message::QuelleWaehlen(b2));
    let _ = app.update(Message::QuelleBearbeiten);
    assert!(sichtbar(
        &app,
        "Abschrift von (Zweitschrift einer anderen Quelle)"
    ));
    let _ = app.update(Message::QuelleAbschrift(Some(b1)));
    let _ = app.update(Message::QuelleSpeichern);
    let m = app.meldung.clone().expect("Meldung");
    assert!(!m.fehler, "{}", m.text);
    assert!(m.text.contains("zusammengeführt"), "{}", m.text);
    let p = app.projekt().unwrap();
    assert_eq!(
        p.quellen.iter().find(|q| q.id == b2).unwrap().abschrift_von,
        Some(b1)
    );
    assert!(
        p.namens_gruppen.len() < vorher,
        "{} → {}",
        vorher,
        p.namens_gruppen.len()
    );
    assert!(sichtbar(&app, "Abschrift von"));
    let _ = app.update(Message::Rueckgaengig);
    assert_eq!(app.projekt().unwrap().namens_gruppen.len(), vorher);
}
