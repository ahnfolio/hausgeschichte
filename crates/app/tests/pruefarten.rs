//! Prüfen › Nach Art: Prüfgründe gruppiert, eine Regel für alle Fälle, Strg+Z nimmt sie zurück.

mod gemeinsam;

use gemeinsam::haselbronn;
use hausgeschichte_app::app::{App, Message, PruefArt, Workspace};
use iced_test::simulator;
use kern::pruefarten::{ART_VERTAUSCHT, ART_ZEILE};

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

fn anzahl(app: &App, art: &str) -> usize {
    let p = app.projekt().unwrap();
    p.pruef_gruppen
        .iter()
        .find(|g| g.art == art)
        .map_or(0, |g| g.anzahl)
}

fn nach_art() -> (tempfile::TempDir, App) {
    let (d, mut app) = haselbronn();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    klick(&mut app, "Nach Art");
    let p = app.projekt().unwrap();
    assert_eq!(p.pruef_art, PruefArt::Arten);
    assert!(
        p.pruef_gruppen.len() > 5,
        "Haselbronn hat viele Arten: {:?}",
        p.pruef_gruppen
    );
    (d, app)
}

#[test]
fn umschalten_zeigt_arten_und_faelle() {
    let (_d, app) = nach_art();
    let p = app.projekt().unwrap();
    // die größte Art ist gewählt, ihre Fälle sind geladen
    let erste = &p.pruef_gruppen[0];
    assert_eq!(p.arten_art.as_deref(), Some(erste.art.as_str()));
    assert_eq!(p.arten_faelle.len(), erste.anzahl);
    assert!(sichtbar(&app, ART_ZEILE));
    assert!(sichtbar(&app, "Fundstellen"));
    assert!(sichtbar(&app, "Ähnliche Namen"));
}

#[test]
fn regel_fuer_untergruppe_und_rueckgaengig() {
    let (_d, mut app) = nach_art();
    klick(&mut app, ART_ZEILE);
    let vorher = anzahl(&app, ART_ZEILE);
    let u = {
        let p = app.projekt().unwrap();
        assert_eq!(p.arten_art.as_deref(), Some(ART_ZEILE));
        p.pruef_gruppen[0].untergruppen[0].clone()
    };
    let detail = u.detail.clone().unwrap();
    assert!(u.anzahl > 1, "{u:?}");
    // „Haselbronn“ heißt auch der Tab: die Untergruppe direkt wählen
    let _ = app.update(Message::ArtDetailWaehlen(Some(detail.clone())));
    {
        let p = app.projekt().unwrap();
        assert_eq!(p.arten_detail.as_deref(), Some(detail.as_str()));
        assert_eq!(p.arten_faelle.len(), u.anzahl);
    }
    klick(
        &mut app,
        &format!("Als Bemerkung übernehmen ({})", u.anzahl),
    );
    // eine Fundstelle kann noch eine andere nicht zugeordnete Zeile haben
    let nachher = anzahl(&app, ART_ZEILE);
    assert!(
        nachher < vorher && nachher >= vorher - u.anzahl,
        "{vorher} → {nachher}"
    );
    let p = app.projekt().unwrap();
    let meldung = app.meldung.as_ref().unwrap();
    assert!(
        meldung
            .text
            .starts_with(&format!("{} Fundstellen geprüft", u.anzahl)),
        "{}",
        meldung.text
    );
    assert!(!meldung.fehler);
    assert_eq!(
        p.rueckgaengig_text(),
        Some("Prüfgründe: Zeile als Bemerkung übernehmen")
    );
    // erledigte Untergruppe: danach alle Fälle der Art
    assert_eq!(p.arten_detail, None);

    let _ = app.update(Message::Rueckgaengig);
    assert_eq!(anzahl(&app, ART_ZEILE), vorher);
}

#[test]
fn namen_tauschen_fuer_alle() {
    let (_d, mut app) = nach_art();
    let vorher = anzahl(&app, ART_VERTAUSCHT);
    assert!(vorher > 0);
    let _ = app.update(Message::ArtWaehlen(ART_VERTAUSCHT.into()));
    assert!(sichtbar(&app, &format!("Belassen ({vorher})")));
    klick(&mut app, &format!("Tauschen ({vorher})"));
    assert_eq!(anzahl(&app, ART_VERTAUSCHT), 0);
    assert!(!app.meldung.as_ref().unwrap().fehler);
    let _ = app.update(Message::Rueckgaengig);
    assert_eq!(anzahl(&app, ART_VERTAUSCHT), vorher);
}

#[test]
fn einzelnen_fall_bestaetigen() {
    let (_d, mut app) = nach_art();
    let art = app.projekt().unwrap().arten_art.clone().unwrap();
    let vorher = anzahl(&app, &art);
    let id = app.projekt().unwrap().arten_faelle[0].id;
    let regel = kern::PruefRegel::fuer(&art)[0];
    let _ = app.update(Message::ArtFallRegel(id, regel));
    assert_eq!(anzahl(&app, &art), vorher - 1);
    assert!(
        app.projekt()
            .unwrap()
            .arten_faelle
            .iter()
            .all(|f| f.id != id)
    );
}

#[test]
fn fall_berichtigen_und_zurueck_nach_art() {
    let (_d, mut app) = nach_art();
    let art = app.projekt().unwrap().arten_art.clone().unwrap();
    let vorher = anzahl(&app, &art);
    klick(&mut app, "Fundstelle berichtigen …");
    {
        let p = app.projekt().unwrap();
        let e = p.erfassung.as_ref().expect("Maske offen");
        assert!(e.aus_pruefen);
        assert_eq!(e.id, Some(p.arten_faelle[0].id));
    }
    let _ = app.update(Message::ErfAbbrechen);
    let p = app.projekt().unwrap();
    assert!(p.erfassung.is_none());
    assert_eq!(
        (p.workspace, p.pruef_art),
        (Workspace::Pruefen, PruefArt::Arten)
    );

    klick(&mut app, "Fundstelle berichtigen …");
    let _ = app.update(Message::ErfSpeichernGeprueft);
    let p = app.projekt().unwrap();
    assert_eq!(
        (p.workspace, p.pruef_art),
        (Workspace::Pruefen, PruefArt::Arten)
    );
    assert_eq!(anzahl(&app, &art), vorher - 1);
}
