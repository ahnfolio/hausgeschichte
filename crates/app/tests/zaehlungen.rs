//! Zählungen: anlegen, Quellen zuordnen, Häuser einander zuordnen, Haus mit früheren Fundstellen.

mod gemeinsam;

use gemeinsam::haselbronn;
use hausgeschichte_app::app::{App, Message, Workspace};
use iced_test::simulator;
use kern::ZuordnungsStatus;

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

fn quelle(app: &App, signatur: &str) -> i64 {
    app.projekt()
        .unwrap()
        .quellen
        .iter()
        .find(|q| q.signatur.as_deref() == Some(signatur))
        .unwrap()
        .id
}

/// Haselbronn mit „Hausnummern“ (B VII 1–3) und „Zählung 1817“ (B VII 4–5).
fn zwei_zaehlungen() -> (tempfile::TempDir, App, i64, i64) {
    let (d, mut app) = haselbronn();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Quellen));
    klick(&mut app, "Zählungen");
    assert!(app.projekt().unwrap().zaehlungen_offen);
    let _ = app.update(Message::ZaehlungName("Zählung 1817".into()));
    klick(&mut app, "Zählung anlegen");
    let p = app.projekt().unwrap();
    assert_eq!(p.zaehlungen.len(), 2);
    assert_eq!(p.rueckgaengig_text(), Some("Zählung anlegen"));
    let alt = p.zaehlungen[0].id;
    let neu = p
        .zaehlungen
        .iter()
        .find(|z| z.name == "Zählung 1817")
        .unwrap()
        .id;
    for s in ["B VII 4", "B VII 5"] {
        let q = quelle(&app, s);
        let _ = app.update(Message::QuelleZaehlung(q, neu));
    }
    (d, app, alt, neu)
}

#[test]
fn zaehlung_anlegen_und_quellen_zuordnen() {
    let (_d, app, alt, neu) = zwei_zaehlungen();
    let p = app.projekt().unwrap();
    let z = |id: i64| p.zaehlungen.iter().find(|z| z.id == id).unwrap().clone();
    assert_eq!(z(alt).quellen, 3);
    assert_eq!(z(neu).quellen, 2);
    let mut ui = simulator(app.view());
    assert!(ui.find("Zählung 1817").is_ok());
}

#[test]
fn haeuser_je_zaehlung() {
    let (_d, mut app, alt, neu) = zwei_zaehlungen();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Haeuser));
    let _ = app.update(Message::ZaehlungWaehlen(neu));
    let p = app.projekt().unwrap();
    assert_eq!(p.zaehlung, Some(neu));
    assert!(p.haeuser.iter().all(|h| h.zaehlung_id == neu));
    assert!(
        p.haeuser.iter().any(|h| h.nr == "161"),
        "161 gibt es nur ab 1817"
    );
    let _ = app.update(Message::ZaehlungWaehlen(alt));
    let p = app.projekt().unwrap();
    assert!(p.haeuser.iter().all(|h| h.zaehlung_id == alt));
    assert!(!p.haeuser.iter().any(|h| h.nr == "161"));
}

#[test]
fn zuordnung_vorschlagen_bestaetigen_und_im_haus_sehen() {
    let (_d, mut app, alt, neu) = zwei_zaehlungen();
    let _ = app.update(Message::ZuordnungVorschlagen { alt, neu });
    let p = app.projekt().unwrap();
    let rathaus = p
        .zuordnungs_liste
        .iter()
        .find(|z| z.alt == "124 ½")
        .expect("Vorschlag für das Rathaus");
    assert_eq!(rathaus.neu, "125");
    assert_eq!(rathaus.status, ZuordnungsStatus::Vorschlag);
    assert!(app.meldung.clone().unwrap().text.contains("Vorschläge"));

    // im Haus bestätigen
    let _ = app.update(Message::ZaehlungWaehlen(neu));
    app.haus_oeffnen("125");
    {
        let h = app.projekt().unwrap().haus.as_ref().unwrap();
        assert_eq!(h.zaehlung_id, neu);
        assert!(
            h.quellen.iter().all(|q| q.als.is_none()),
            "Vorschlag zeigt noch nichts"
        );
    }
    klick(&mut app, "Bestätigen");
    let h = app.projekt().unwrap().haus.as_ref().unwrap();
    let frueher = h
        .quellen
        .iter()
        .find(|q| q.quelle.signatur.as_deref() == Some("B VII 1"))
        .expect("B VII 1 über die Zuordnung");
    assert_eq!(frueher.als.as_deref(), Some("Nr. 124 ½ (Hausnummern)"));
    {
        let mut ui = simulator(app.view());
        // fortlaufende Folge: Beleg aus der früheren Zählung
        assert!(ui.find("B VII 1 als Nr. 124 ½").is_ok());
    }
    assert_eq!(
        app.projekt().unwrap().rueckgaengig_text(),
        Some("Zuordnung bestätigen")
    );
    let _ = app.update(Message::Rueckgaengig);
    let h = app.projekt().unwrap().haus.as_ref().unwrap();
    assert!(h.quellen.iter().all(|q| q.als.is_none()));
}

#[test]
fn eine_zaehlung_zeigt_keine_auswahl() {
    let (_d, app) = haselbronn();
    let mut ui = simulator(app.view());
    assert!(
        ui.find("Hausnummern").is_err(),
        "bei nur einer Zählung bleibt das Konzept unsichtbar"
    );
}

#[test]
fn alle_vorschlaege_bestaetigen() {
    let (_d, mut app, alt, neu) = zwei_zaehlungen();
    let _ = app.update(Message::ZuordnungVorschlagen { alt, neu });
    klick(&mut app, "Alle Vorschläge bestätigen");
    let p = app.projekt().unwrap();
    assert!(
        p.zuordnungs_liste
            .iter()
            .all(|z| z.status == ZuordnungsStatus::Sicher)
    );
    assert_eq!(p.rueckgaengig_text(), Some("Alle Vorschläge bestätigen"));
    let _ = app.update(Message::Rueckgaengig);
    assert!(
        app.projekt()
            .unwrap()
            .zuordnungs_liste
            .iter()
            .all(|z| z.status == ZuordnungsStatus::Vorschlag)
    );
}
