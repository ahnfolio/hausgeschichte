//! Fundstellen-Maske: anlegen, bearbeiten, löschen; neue Quelle.

mod gemeinsam;

use gemeinsam::haselbronn;
use hausgeschichte_app::app::{ErfFeld, GebaeudeFeld, Message, QuellenFeld, Workspace, ZeilenFeld};
use iced_test::selector::{Candidate, Target};
use iced_test::simulator;
use iced_test::simulator::Simulator;

fn klick(app: &hausgeschichte_app::app::App, text: &str) -> Vec<Message> {
    klick_in(app, text, (1024.0, 768.0))
}

/// Klick in einer bestimmten Fenstergröße; was weiter unten steht, braucht ein hohes Fenster.
fn klick_in(app: &hausgeschichte_app::app::App, text: &str, groesse: (f32, f32)) -> Vec<Message> {
    let mut ui = Simulator::with_size(iced::Settings::default(), groesse, app.view());
    ui.click(text).unwrap_or_else(|e| panic!("{text}: {e:?}"));
    ui.into_messages().collect()
}

fn alle(app: &mut hausgeschichte_app::app::App, nachrichten: Vec<Message>) {
    for m in nachrichten {
        let _ = app.update(m);
    }
}

#[test]
fn neue_fundstelle_im_offenen_haus() {
    let (_d, mut app) = haselbronn();
    app.haus_oeffnen("102");
    let n = klick(&app, "Neue Fundstelle");
    assert!(n.iter().any(|m| matches!(m, Message::FundstelleNeu)));
    alle(&mut app, n);
    let e = app
        .projekt()
        .unwrap()
        .erfassung
        .as_ref()
        .expect("Maske offen");
    assert_eq!(e.haus, "102", "mit dem offenen Haus vorbelegt");
    assert!(e.quelle.is_some());
    assert_eq!(e.zeilen.len(), 1, "eine leere Personenzeile");
    {
        let mut ui = simulator(app.view());
        assert!(ui.find("Neue Fundstelle anlegen").is_ok());
    }

    let _ = app.update(Message::ErfFeld(ErfFeld::Angabe, "S. 7".into()));
    let _ = app.update(Message::ErfZeile(0, ZeilenFeld::Vorname, "Hans".into()));
    let _ = app.update(Message::ErfZeile(0, ZeilenFeld::Nachname, "Kraus".into()));
    let _ = app.update(Message::ErfZeile(0, ZeilenFeld::Jahr, "1850".into()));
    {
        let n = klick(&app, "Speichern");
        alle(&mut app, n);
    }

    let p = app.projekt().unwrap();
    assert!(p.erfassung.is_none(), "Maske geschlossen");
    assert!(!app.meldung.clone().unwrap().fehler);
    assert_eq!(p.rueckgaengig_text(), Some("Fundstelle anlegen"));
    let h = p.haus.as_ref().expect("Haus 102 offen");
    assert_eq!(h.nr, "102");
    let f = h
        .quellen
        .iter()
        .flat_map(|q| &q.fundstellen)
        .find(|f| f.angabe == "S. 7")
        .expect("neue Fundstelle im Haus");
    assert_eq!(f.nennungen[0].name(), "Hans Kraus");
    assert_eq!(f.nennungen[0].jahr, Some(1850));
    assert_eq!(f.nennungen[0].rolle, "Besitzer", "Rolle vorbelegt");
}

#[test]
fn speichern_bleibt_im_kleinen_fenster_erreichbar() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::FundstelleNeu);
    for _ in 0..15 {
        let _ = app.update(Message::ErfZeileNeu);
    }
    let klein = (900.0, 500.0);
    let n = klick_in(&app, "Speichern", klein);
    assert!(n.iter().any(|m| matches!(m, Message::ErfSpeichern)));
    let n = klick_in(&app, "Abbrechen", klein);
    assert!(n.iter().any(|m| matches!(m, Message::ErfAbbrechen)));
}

#[test]
fn person_hinzufuegen_und_entfernen() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::FundstelleNeu);
    {
        let n = klick(&app, "Person hinzufügen");
        alle(&mut app, n);
    }
    assert_eq!(
        app.projekt()
            .unwrap()
            .erfassung
            .as_ref()
            .unwrap()
            .zeilen
            .len(),
        2
    );
    let _ = app.update(Message::ErfZeileWeg(0));
    assert_eq!(
        app.projekt()
            .unwrap()
            .erfassung
            .as_ref()
            .unwrap()
            .zeilen
            .len(),
        1
    );
}

#[test]
fn fehler_bleiben_in_der_maske() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::FundstelleNeu);
    let _ = app.update(Message::ErfSpeichern);
    assert!(app.meldung.clone().unwrap().fehler);
    assert!(app.projekt().unwrap().erfassung.is_some());

    let _ = app.update(Message::ErfFeld(ErfFeld::Angabe, "S. 7".into()));
    let _ = app.update(Message::ErfZeile(0, ZeilenFeld::Nachname, "Kraus".into()));
    let _ = app.update(Message::ErfZeile(0, ZeilenFeld::Jahr, "18x0".into()));
    let _ = app.update(Message::ErfSpeichern);
    let m = app.meldung.clone().unwrap();
    assert!(m.fehler);
    assert!(m.text.contains("Zeile 1"), "{}", m.text);
    assert!(app.projekt().unwrap().erfassung.is_some());
}

#[test]
fn abbrechen_schliesst_ohne_speichern() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::FundstelleNeu);
    let _ = app.update(Message::ErfFeld(ErfFeld::Angabe, "S. 7".into()));
    {
        let n = klick(&app, "Abbrechen");
        alle(&mut app, n);
    }
    let p = app.projekt().unwrap();
    assert!(p.erfassung.is_none());
    assert_eq!(p.rueckgaengig_text(), Some("Brandkataster importieren"));
}

fn erste_fundstelle_von_102(app: &hausgeschichte_app::app::App) -> (i64, i64) {
    let h = app.projekt().unwrap().haus.as_ref().unwrap();
    let f = &h.quellen[0].fundstellen[0];
    (f.id, f.nennungen[0].ereignis_id)
}

#[test]
fn bearbeiten_aus_der_herkunft() {
    let (_d, mut app) = haselbronn();
    app.haus_oeffnen("102");
    let (id, ereignis) = erste_fundstelle_von_102(&app);
    let _ = app.update(Message::NennungWaehlen(ereignis));
    // „Bearbeiten“ heißt auch ein Menü; gemeint ist der Knopf in der Herkunft, rechts
    let n: Vec<Message> = {
        let mut ui = simulator(app.view());
        ui.click(|k: Candidate<'_>| match k {
            Candidate::Text {
                content: "Bearbeiten",
                bounds,
                ..
            } if bounds.x > 500.0 => Some(Target::from(k)),
            _ => None,
        })
        .unwrap();
        ui.into_messages().collect()
    };
    assert!(
        n.iter()
            .any(|m| matches!(m, Message::FundstelleBearbeiten(i) if *i == id)),
        "{n:?}"
    );
    alle(&mut app, n);
    let e = app.projekt().unwrap().erfassung.as_ref().unwrap();
    assert_eq!(e.id, Some(id));
    assert_eq!(e.haus, "102");
    assert!(!e.zeilen.is_empty());
    assert!(!e.originaltext.text().trim().is_empty());

    let _ = app.update(Message::ErfZeile(0, ZeilenFeld::Beruf, "Häcker".into()));
    let _ = app.update(Message::ErfSpeichern);
    let p = app.projekt().unwrap();
    assert_eq!(p.rueckgaengig_text(), Some("Fundstelle ändern"));
    let f = p.projekt.fundstelle(id).unwrap().unwrap();
    assert_eq!(f.nennungen[0].beruf.as_deref(), Some("Häcker"));
}

#[test]
fn loeschen_und_rueckgaengig() {
    let (_d, mut app) = haselbronn();
    app.haus_oeffnen("102");
    let (id, _) = erste_fundstelle_von_102(&app);
    let _ = app.update(Message::FundstelleBearbeiten(id));
    {
        let n = klick(&app, "Fundstelle löschen");
        alle(&mut app, n);
    }
    let p = app.projekt().unwrap();
    assert!(p.erfassung.is_none());
    assert!(p.projekt.fundstelle(id).unwrap().is_none());
    assert_eq!(p.rueckgaengig_text(), Some("Fundstelle löschen"));
    let _ = app.update(Message::Rueckgaengig);
    assert!(
        app.projekt()
            .unwrap()
            .projekt
            .fundstelle(id)
            .unwrap()
            .is_some()
    );
}

#[test]
fn neue_quelle_und_fundstelle_ohne_haus() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Quellen));
    {
        let n = klick(&app, "Neue Quelle");
        alle(&mut app, n);
    }
    let _ = app.update(Message::QuelleFeld(
        QuellenFeld::Titel,
        "Kirchenbuch Haselbronn".into(),
    ));
    let _ = app.update(Message::QuelleSpeichern);
    let p = app.projekt().unwrap();
    assert_eq!(p.quellen.len(), 6);
    let neu = p
        .quellen
        .iter()
        .find(|q| q.titel == "Kirchenbuch Haselbronn")
        .unwrap()
        .id;
    assert_eq!(p.quelle_gewaehlt, Some(neu));
    assert_eq!(p.rueckgaengig_text(), Some("Quelle anlegen"));

    let _ = app.update(Message::FundstelleNeu);
    assert_eq!(
        app.projekt().unwrap().erfassung.as_ref().unwrap().quelle,
        Some(neu),
        "mit der gewählten Quelle vorbelegt"
    );
    let _ = app.update(Message::ErfFeld(ErfFeld::Angabe, "S. 12".into()));
    let _ = app.update(Message::ErfZeile(0, ZeilenFeld::Rolle, "Taufe".into()));
    let _ = app.update(Message::ErfZeile(0, ZeilenFeld::Vorname, "Anna".into()));
    let _ = app.update(Message::ErfZeile(0, ZeilenFeld::Nachname, "Graus".into()));
    let _ = app.update(Message::ErfSpeichern);
    let p = app.projekt().unwrap();
    assert!(p.erfassung.is_none(), "{:?}", app.meldung);
    assert_eq!(p.workspace, Workspace::Quellen);
    assert_eq!(p.fundstellen.len(), 1);
    assert_eq!(p.fundstellen[0].angabe, "S. 12");

    {
        let n = klick(&app, "S. 12");
        alle(&mut app, n);
    }
    assert_eq!(
        app.projekt().unwrap().erfassung.as_ref().unwrap().zeilen[0].rolle,
        "Taufe"
    );
}

#[test]
fn ohne_quelle_keine_maske() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = hausgeschichte_app::app::App::mit_zuletzt(Some(dir.path().join("z.json")));
    let _ = app.update(Message::NeuesProjektGewaehlt(Some(
        dir.path().join("leer.hausgeschichte"),
    )));
    let _ = app.update(Message::FundstelleNeu);
    assert!(app.projekt().unwrap().erfassung.is_none());
    let m = app.meldung.clone().unwrap();
    assert!(m.text.contains("Neue Quelle"), "{}", m.text);
}

#[test]
fn neue_quelle_wechselt_zu_quellen() {
    let (_d, mut app) = haselbronn();
    app.haus_oeffnen("102");
    let _ = app.update(Message::QuelleNeu);
    let p = app.projekt().unwrap();
    assert_eq!(p.workspace, Workspace::Quellen);
    assert!(p.quelle_entwurf.as_ref().is_some_and(|e| e.neu));
}

// ---------- Gebäude und Werte ----------

fn fundstelle_mit_gebaeuden(app: &hausgeschichte_app::app::App) -> i64 {
    let h = app.projekt().unwrap().haus.as_ref().unwrap();
    h.quellen
        .iter()
        .find(|q| q.quelle.signatur.as_deref() == Some("B VII 4"))
        .unwrap()
        .fundstellen[0]
        .id
}

#[test]
fn gebaeude_aendern_hinzufuegen_loeschen_und_rueckgaengig() {
    let (_d, mut app) = haselbronn();
    app.haus_oeffnen("102");
    let id = fundstelle_mit_gebaeuden(&app);
    let vorher = app
        .projekt()
        .unwrap()
        .projekt
        .fundstelle(id)
        .unwrap()
        .unwrap()
        .gebaeude;
    assert_eq!(vorher.len(), 4, "{vorher:?}");
    let _ = app.update(Message::FundstelleBearbeiten(id));
    {
        let e = app.projekt().unwrap().erfassung.as_ref().unwrap();
        assert_eq!(e.gebaeude.len(), 4, "bestehende Gebäude in der Maske");
        assert_eq!(e.gebaeude[0].art, "Gasthaus");
        assert_eq!(e.gebaeude[0].wert, "550");
        assert!(!e.gebaeude_arten.is_empty(), "Auswahl vorhandener Arten");
        let mut ui = simulator(app.view());
        assert!(ui.find("Gebäude und Werte").is_ok());
    }
    {
        let n = klick_in(&app, "Gebäude hinzufügen", (1024.0, 1600.0));
        alle(&mut app, n);
    }
    let _ = app.update(Message::ErfGebaeude(
        4,
        GebaeudeFeld::Art,
        "Holzremise".into(),
    ));
    let _ = app.update(Message::ErfGebaeude(4, GebaeudeFeld::Wert, "30".into()));
    let _ = app.update(Message::ErfGebaeude(
        4,
        GebaeudeFeld::Bemerkung,
        "Nr. 306".into(),
    ));
    let _ = app.update(Message::ErfGebaeude(0, GebaeudeFeld::Wert, "600".into()));
    let _ = app.update(Message::ErfGebaeudeWeg(1));
    let _ = app.update(Message::ErfSpeichern);
    assert!(
        app.projekt().unwrap().erfassung.is_none(),
        "{:?}",
        app.meldung
    );
    let g = app
        .projekt()
        .unwrap()
        .projekt
        .fundstelle(id)
        .unwrap()
        .unwrap()
        .gebaeude;
    let kurz: Vec<(&str, Option<i64>)> = g
        .iter()
        .map(|g| (g.bezeichnung.as_str(), g.wert_fl))
        .collect();
    assert_eq!(
        kurz,
        [
            ("Gasthaus", Some(600)),
            ("Stallung", Some(100)),
            ("Nebenbau", Some(150)),
            ("Holzremise (Nr. 306)", Some(30)),
        ]
    );
    assert_eq!(g[0].jahr, Some(1831), "Datum bleibt erhalten");

    let _ = app.update(Message::Rueckgaengig);
    let g = app
        .projekt()
        .unwrap()
        .projekt
        .fundstelle(id)
        .unwrap()
        .unwrap()
        .gebaeude;
    assert_eq!(g, vorher, "Rückgängig stellt die Gebäude wieder her");
}

#[test]
fn neue_fundstelle_mit_neuschaetzung() {
    let (_d, mut app) = haselbronn();
    app.haus_oeffnen("102");
    let _ = app.update(Message::FundstelleNeu);
    let _ = app.update(Message::ErfFeld(ErfFeld::Angabe, "S. 8".into()));
    let _ = app.update(Message::ErfZeileWeg(0));
    let _ = app.update(Message::ErfGebaeudeNeu);
    let _ = app.update(Message::ErfGebaeude(0, GebaeudeFeld::Art, "Scheuer".into()));
    let _ = app.update(Message::ErfGebaeude(
        0,
        GebaeudeFeld::Wert,
        "100 fl.".into(),
    ));
    let _ = app.update(Message::ErfGebaeude(0, GebaeudeFeld::WertNeu, "80".into()));
    let _ = app.update(Message::ErfGebaeude(0, GebaeudeFeld::Datum, "1840".into()));
    let _ = app.update(Message::ErfSpeichern);
    let p = app.projekt().unwrap();
    assert!(p.erfassung.is_none(), "{:?}", app.meldung);
    let f = p
        .haus
        .as_ref()
        .unwrap()
        .quellen
        .iter()
        .flat_map(|q| &q.fundstellen)
        .find(|f| f.angabe == "S. 8")
        .unwrap();
    let kurz: Vec<(Option<i64>, Option<i32>)> =
        f.gebaeude.iter().map(|g| (g.wert_fl, g.jahr)).collect();
    assert_eq!(kurz, [(Some(100), None), (Some(80), Some(1840))]);
}

#[test]
fn gebaeude_ohne_art_bleibt_in_der_maske() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::FundstelleNeu);
    let _ = app.update(Message::ErfFeld(ErfFeld::Angabe, "S. 8".into()));
    let _ = app.update(Message::ErfZeileWeg(0));
    let _ = app.update(Message::ErfGebaeudeNeu);
    let _ = app.update(Message::ErfGebaeude(0, GebaeudeFeld::Wert, "100".into()));
    let _ = app.update(Message::ErfSpeichern);
    let m = app.meldung.clone().unwrap();
    assert!(m.fehler);
    assert!(m.text.contains("Gebäudezeile 1"), "{}", m.text);
    assert!(app.projekt().unwrap().erfassung.is_some());
}
