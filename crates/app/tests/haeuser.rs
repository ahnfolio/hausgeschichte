//! Aufgaben 5 und 6: Häuser-Übersicht, Hausansicht und Herkunft.

mod gemeinsam;

use gemeinsam::haselbronn;
use hausgeschichte_app::app::{FolgeAnsicht, Message};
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
        "Besitzerfolge",
        "Fortlaufend",
        "Nach Quellen",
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
    // Haus 1: in B VII 2 steht nur „x“ (sichtbar in der Ansicht nach Quellen)
    let (_d, mut app) = haus("1");
    let _ = app.update(Message::FolgeAnsichtWaehlen(FolgeAnsicht::NachQuellen));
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

// ---------- Fortlaufende Besitzerfolge ----------

const HINWEIS_FOLGE: &str = "Reihenfolge aus der Folge in den Quellen; „und“: gemeinsame Besitzer, „nun“: Nachfolger. Jahre nur, wo sie in der Quelle stehen.";
const HINWEIS_QUELLEN: &str = "Balken: Zeitraum der Quelle. Punkte: Jahr, wie es in der Quelle steht. Besitzjahre werden nicht geschätzt.";

#[test]
fn fortlaufende_folge_ist_standard() {
    let (_d, app) = haus("102");
    let p = app.projekt().unwrap();
    assert_eq!(p.folge_ansicht, FolgeAnsicht::Fortlaufend);
    let folge = p.haus.as_ref().unwrap().besitzerfolge();
    assert!(folge.len() > 1, "{folge:?}");
    let mut ui = simulator(app.view());
    assert!(ui.find(HINWEIS_FOLGE).is_ok(), "Hinweis fehlt");
    assert!(ui.find(HINWEIS_QUELLEN).is_err(), "alte Ansicht sichtbar");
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
        assert!(ui.find(HINWEIS_FOLGE).is_ok(), "Folge bleibt sichtbar");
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
fn umschalten_auf_nach_quellen() {
    let (_d, mut app) = haus("102");
    let nachrichten: Vec<Message> = {
        let mut ui = simulator(app.view());
        ui.click("Nach Quellen").unwrap();
        ui.into_messages().collect()
    };
    assert!(
        nachrichten
            .iter()
            .any(|m| matches!(m, Message::FolgeAnsichtWaehlen(FolgeAnsicht::NachQuellen))),
        "{nachrichten:?}"
    );
    for m in nachrichten {
        let _ = app.update(m);
    }
    {
        let mut ui = simulator(app.view());
        assert!(ui.find(HINWEIS_QUELLEN).is_ok(), "alte Ansicht fehlt");
        assert!(ui.find(HINWEIS_FOLGE).is_err());
        for text in ["B VII 1", "B VII 3", "B VII 5", "Martin Falkner"] {
            assert!(ui.find(text).is_ok(), "„{text}“ fehlt");
        }
    }
    // die Wahl bleibt beim Blättern zum nächsten Haus
    let _ = app.update(Message::HausOeffnen("103".into()));
    assert_eq!(
        app.projekt().unwrap().folge_ansicht,
        FolgeAnsicht::NachQuellen
    );
    let _ = app.update(Message::FolgeAnsichtWaehlen(FolgeAnsicht::Fortlaufend));
    let mut ui = simulator(app.view());
    assert!(ui.find(HINWEIS_FOLGE).is_ok());
}

#[test]
fn haus_102_zeigt_wertgeschichte() {
    let (_d, app) = haus("102");
    let mut ui = simulator(app.view());
    for text in [
        "Wertgeschichte",
        "Gasthaus",
        "Summe",
        "650",
        "700 → 1.050",
        "400 → 550",
    ] {
        assert!(ui.find(text).is_ok(), "„{text}“ fehlt");
    }
}
