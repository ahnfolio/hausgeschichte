//! Aufgaben 5 und 6: Häuser-Übersicht, Hausansicht und Herkunft.

mod gemeinsam;

use gemeinsam::haselbronn;
use hausgeschichte_app::app::{HausReiter, Message};
use iced_test::simulator;

#[test]
fn uebersicht_zeigt_gruppen_und_kacheln() {
    let (_d, app) = haselbronn();
    let mut ui = simulator(app.view());
    for text in [
        "Alle Häuser",
        "1–99",
        "100–161",
        "101 ½",
        "102",
        "161",
        "Mit Prüfgrund",
    ] {
        assert!(ui.find(text).is_ok(), "„{text}“ fehlt");
    }
}

#[test]
fn klick_auf_kachel_oeffnet_haus() {
    let (_d, mut app) = haselbronn();
    let nachrichten: Vec<Message> = {
        let mut ui = simulator(app.view());
        ui.click("102").unwrap();
        ui.into_messages().collect()
    };
    assert!(
        nachrichten
            .iter()
            .any(|m| matches!(m, Message::HausOeffnen(nr) if nr == "102")),
        "{nachrichten:?}"
    );
    for m in nachrichten {
        let _ = app.update(m);
    }
    assert_eq!(app.projekt().unwrap().haus.as_ref().unwrap().nr, "102");
    let _ = app.update(Message::AlleHaeuser);
    assert!(app.projekt().unwrap().haus.is_none());
}

#[test]
fn filter_mit_pruefgrund() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::FilterPruefen(true));
    let mut ui = simulator(app.view());
    assert!(ui.find("1").is_ok(), "Haus 1 hat einen Prüfgrund");
    assert!(ui.find("2").is_err(), "Haus 2 hat keinen Prüfgrund");
}

#[test]
fn unbekanntes_haus_meldet() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::HausOeffnen("999".into()));
    assert!(app.projekt().unwrap().haus.is_none());
    assert!(app.meldung.as_ref().unwrap().text.contains("999"));
}

// ---------- Aufgabe 6: Hausansicht und Herkunft ----------

fn haus(nr: &str) -> (tempfile::TempDir, hausgeschichte_app::app::App) {
    let (d, mut app) = haselbronn();
    let _ = app.update(Message::HausOeffnen(nr.into()));
    (d, app)
}

#[test]
fn haus_102_zeigt_besitzerfolge() {
    let (_d, app) = haus("102");
    let mut ui = simulator(app.view());
    for text in [
        "Haus 102",
        "Besitzer",
        "Gebäude und Werte",
        "Quellen",
        "B VII 1 · Urkunde 1783",
        "B VII 2",
        "B VII 4",
        "B VII 5 · Austritt 1825",
        "Martin Falkner",
        "Joseph Rosengarten",
        "101 ½",
        "103",
        "Alle Häuser",
    ] {
        assert!(ui.find(text).is_ok(), "„{text}“ fehlt");
    }
}

#[test]
fn name_anklicken_zeigt_herkunft() {
    let (_d, mut app) = haus("102");
    let nachrichten: Vec<Message> = {
        let mut ui = simulator(app.view());
        ui.click("Joseph Rosengarten").unwrap();
        ui.into_messages().collect()
    };
    assert!(
        nachrichten
            .iter()
            .any(|m| matches!(m, Message::NennungWaehlen(_))),
        "{nachrichten:?}"
    );
    for m in nachrichten {
        let _ = app.update(m);
    }
    let mut ui = simulator(app.view());
    assert!(ui.find("Herkunft").is_ok());
    assert!(
        ui.find("Brandkataster B VII 4, Nr. 102, fortl. Nr. 104")
            .is_ok()
    );
    // der Originaltext steht in der Seitenleiste (Tabulatoren als Abstände)
    assert!(
        ui.find("      Joseph Rosengarten").is_ok(),
        "Originaltext fehlt"
    );
}

#[test]
fn zeilen_mit_namen() {
    let original = vec![
        "102\t50\tMartin Falkner".to_string(),
        "\t\tMarktschiffer".into(),
        "\t\tnun".into(),
        "\t\tWilhelm Vogelgsang".into(),
    ];
    assert_eq!(
        hausgeschichte_app::haeuser::zeilen_mit(&original, Some("Martin Falkner")),
        vec![0]
    );
    assert_eq!(
        hausgeschichte_app::haeuser::zeilen_mit(&original, Some("Wilhelm Vogelgsang")),
        vec![3]
    );
    assert!(hausgeschichte_app::haeuser::zeilen_mit(&original, Some("Adam Rein")).is_empty());
    assert!(hausgeschichte_app::haeuser::zeilen_mit(&original, None).is_empty());
    // Beruf aus der Folgezeile angehängt: kürzerer Anfang findet die Zeile
    assert_eq!(
        hausgeschichte_app::haeuser::zeilen_mit(&original, Some("Martin Falkner Marktschiffer")),
        vec![0]
    );
    // nur ein Wort bleibt nicht übrig: „Falkner“ allein wäre zu unsicher
    assert!(hausgeschichte_app::haeuser::zeilen_mit(&original, Some("Peter Falkner")).is_empty());
}

#[test]
fn quelle_ohne_besitzer() {
    // Haus 1: in B VII 2 steht nur „x“ (sichtbar im Reiter Quellen)
    let (_d, mut app) = haus("1");
    let _ = app.update(Message::HausReiterWaehlen(HausReiter::Quellen));
    let mut ui = simulator(app.view());
    assert!(ui.find("keine Besitzer genannt").is_ok());
}

#[test]
fn blaettern_zum_naechsten_haus() {
    let (_d, mut app) = haus("102");
    let nachrichten: Vec<Message> = {
        let mut ui = simulator(app.view());
        ui.click("103").unwrap();
        ui.into_messages().collect()
    };
    for m in nachrichten {
        let _ = app.update(m);
    }
    assert_eq!(app.projekt().unwrap().haus.as_ref().unwrap().nr, "103");
}

// ---------- Reiter ----------

#[test]
fn besitzer_sind_der_erste_reiter() {
    let (_d, app) = haus("102");
    let p = app.projekt().unwrap();
    assert_eq!(p.haus_reiter, HausReiter::Besitzer);
    let folge = p.haus.as_ref().unwrap().besitzerfolge();
    assert!(folge.len() > 1, "{folge:?}");
    let mut ui = simulator(app.view());
    assert!(ui.find("Summe").is_err(), "Werte nur in ihrem Reiter");
    for b in &folge {
        assert!(ui.find(b.name.as_str()).is_ok(), "„{}“ fehlt", b.name);
    }
}

#[test]
fn klick_auf_beleg_oeffnet_herkunft() {
    let (_d, mut app) = haus("102");
    let folge = app
        .projekt()
        .unwrap()
        .haus
        .as_ref()
        .unwrap()
        .besitzerfolge();
    let rosengarten = folge
        .iter()
        .find(|b| b.name == "Joseph Rosengarten")
        .expect("Joseph Rosengarten in der Folge");
    let belege: Vec<i64> = folge
        .iter()
        .flat_map(|b| &b.belege)
        .map(|b| b.ereignis_id)
        .collect();
    let nachrichten: Vec<Message> = {
        let mut ui = simulator(app.view());
        ui.click("B VII 4").unwrap();
        ui.into_messages().collect()
    };
    let gewaehlt = nachrichten
        .iter()
        .find_map(|m| match m {
            Message::NennungWaehlen(e) => Some(*e),
            _ => None,
        })
        .expect("Klick wählt eine Nennung");
    assert!(belege.contains(&gewaehlt), "Klick wählt einen Beleg");
    for m in nachrichten {
        let _ = app.update(m);
    }
    {
        let mut ui = simulator(app.view());
        assert!(ui.find("Herkunft").is_ok());
        assert!(
            ui.find("Martin Falkner").is_ok(),
            "Besitzer bleiben sichtbar"
        );
    }

    // Beleg des zweiten Besitzers in B VII 4: die Herkunft zeigt dessen Fundstelle
    let beleg = rosengarten
        .belege
        .iter()
        .find(|b| b.quelle == "B VII 4")
        .unwrap();
    let _ = app.update(Message::NennungWaehlen(beleg.ereignis_id));
    let mut ui = simulator(app.view());
    assert!(
        ui.find("Brandkataster B VII 4, Nr. 102, fortl. Nr. 104")
            .is_ok()
    );
}

#[test]
fn reiter_quellen() {
    let (_d, mut app) = haus("102");
    let nachrichten: Vec<Message> = {
        let mut ui = simulator(app.view());
        ui.click("Quellen").unwrap();
        ui.into_messages().collect()
    };
    assert!(
        nachrichten
            .iter()
            .any(|m| matches!(m, Message::HausReiterWaehlen(HausReiter::Quellen))),
        "{nachrichten:?}"
    );
    for m in nachrichten {
        let _ = app.update(m);
    }
    {
        let mut ui = simulator(app.view());
        assert!(
            ui.find("danach").is_err(),
            "die Besitzer stehen nur in ihrem Reiter"
        );
        for text in ["B VII 1", "B VII 3", "B VII 5", "Martin Falkner"] {
            assert!(ui.find(text).is_ok(), "„{text}“ fehlt");
        }
    }
    // die Wahl bleibt beim Blättern zum nächsten Haus
    let _ = app.update(Message::HausOeffnen("103".into()));
    assert_eq!(app.projekt().unwrap().haus_reiter, HausReiter::Quellen);
    let _ = app.update(Message::HausReiterWaehlen(HausReiter::Besitzer));
    let folge = app.projekt().unwrap().haus.as_ref().unwrap();
    let erster = folge.besitzerfolge()[0].name.clone();
    assert!(simulator(app.view()).find(erster.as_str()).is_ok());
}

#[test]
fn haus_102_zeigt_werte() {
    let (_d, mut app) = haus("102");
    let _ = app.update(Message::HausReiterWaehlen(HausReiter::Werte));
    let mut ui = simulator(app.view());
    for text in [
        "Werte in Gulden",
        "Gasthaus",
        "Summe",
        "650",
        "700 → 1.050",
        "400 → 550",
    ] {
        assert!(ui.find(text).is_ok(), "„{text}“ fehlt");
    }
}

#[test]
fn reiter_ohne_inhalt_fehlt() {
    // Haus ohne Gebäude: die Wahl „Werte“ bleibt, gezeigt werden solange die Besitzer
    let (_d, mut app) = haus("102");
    let _ = app.update(Message::HausReiterWaehlen(HausReiter::Werte));
    let h = app.projekt_mut().unwrap().haus.as_mut().unwrap();
    for f in h.quellen.iter_mut().flat_map(|q| &mut q.fundstellen) {
        f.gebaeude.clear();
    }
    {
        let mut ui = simulator(app.view());
        assert!(ui.find("Gebäude und Werte").is_err());
        assert!(ui.find("Joseph Rosengarten").is_ok());
    }
    let _ = app.update(Message::HausOeffnen("102".into()));
    assert!(simulator(app.view()).find("Summe").is_ok());
}

#[test]
fn stellen_pruefen_geht_reihum() {
    let (_d, mut app) = haselbronn();
    // das Haus mit den meisten unsicheren Stellen
    let (nr, stellen) = {
        let p = app.projekt().unwrap();
        p.haeuser
            .iter()
            .filter(|h| h.pruefen)
            .map(|h| p.projekt.haus_ansicht(&h.nr).unwrap().unwrap())
            .map(|h| {
                let stellen: Vec<i64> = h
                    .quellen
                    .iter()
                    .flat_map(|q| &q.fundstellen)
                    .filter(|f| f.status_pruefen)
                    .filter_map(|f| f.nennungen.first())
                    .map(|n| n.ereignis_id)
                    .collect();
                (h.nr, stellen)
            })
            .max_by_key(|(_, s)| s.len())
            .unwrap()
    };
    app.haus_oeffnen(&nr);
    let knopf = match stellen.len() {
        1 => "1 Stelle prüfen".to_string(),
        n => format!("{n} Stellen prüfen"),
    };
    for erwartet in stellen.iter().chain(&stellen[..1]) {
        let nachrichten: Vec<Message> = {
            let mut ui = simulator(app.view());
            ui.click(knopf.as_str()).unwrap();
            ui.into_messages().collect()
        };
        for m in nachrichten {
            let _ = app.update(m);
        }
        assert_eq!(app.projekt().unwrap().auswahl, Some(*erwartet));
    }
}
