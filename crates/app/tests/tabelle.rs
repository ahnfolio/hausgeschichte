//! Tabelle importieren: Datei, Quelle, Spalten, Vorschau; Brandkataster wird erkannt.

mod gemeinsam;

use std::path::PathBuf;

use hausgeschichte_app::app::{App, ImportSchritt, Message, QuellenFeld, Workspace};
use iced_test::simulator;
use import_tabelle::{Beginn, Spalte};

fn steuerliste() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../import-tabelle/tests/daten/steuerliste.csv")
}

fn leeres_projekt(dir: &tempfile::TempDir) -> App {
    let mut a = App::mit_zuletzt(Some(dir.path().join("z.json")));
    let _ = a.update(Message::NeuesProjektGewaehlt(Some(
        dir.path().join("ort.hausgeschichte"),
    )));
    a
}

fn schritt(a: &App) -> Option<ImportSchritt> {
    a.projekt()
        .and_then(|p| p.tabellen_import.as_ref())
        .map(|i| i.schritt)
}

fn klick(a: &mut App, text: &str) {
    let n: Vec<Message> = {
        let mut ui = simulator(a.view());
        ui.click(text).unwrap_or_else(|e| panic!("{text}: {e:?}"));
        ui.into_messages().collect()
    };
    for m in n {
        let _ = a.update(m);
    }
}

#[test]
fn tabelle_wird_quelle() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = leeres_projekt(&dir);
    let _ = a.update(Message::TabelleGewaehlt(Some(vec![steuerliste()])));
    assert_eq!(schritt(&a), Some(ImportSchritt::Quelle));
    let imp = a.projekt().unwrap().tabellen_import.as_ref().unwrap();
    assert_eq!(imp.quelle.titel, "steuerliste", "Titel aus dem Dateinamen");
    {
        let mut ui = simulator(a.view());
        assert!(ui.find("Tabelle importieren").is_ok());
        assert!(ui.find("Vorschau und Prüfgründe").is_ok());
    }
    let _ = a.update(Message::ImpQuelleFeld(
        QuellenFeld::Titel,
        "Steuerliste 1820".into(),
    ));
    klick(&mut a, "Weiter");
    assert_eq!(schritt(&a), Some(ImportSchritt::Spalten));
    {
        let mut ui = simulator(a.view());
        assert!(ui.find("Was steht in welcher Spalte?").is_ok());
        assert!(
            ui.find("Johann Adam Kraus").is_ok(),
            "Inhalt der Tabelle sichtbar"
        );
    }
    klick(&mut a, "Weiter zur Vorschau");
    assert_eq!(schritt(&a), Some(ImportSchritt::Vorschau));
    assert_eq!(
        a.projekt()
            .unwrap()
            .tabellen_import
            .as_ref()
            .unwrap()
            .eintraege
            .len(),
        5
    );
    {
        let mut ui = simulator(a.view());
        assert!(ui.find("Hausnummer „Kirche“ nicht erkannt").is_ok());
    }
    klick(&mut a, "Importieren");
    let p = a.projekt().unwrap();
    assert!(p.tabellen_import.is_none());
    assert_eq!(p.workspace, Workspace::Quellen);
    assert_eq!(p.quellen.len(), 1);
    assert_eq!(p.quelle_gewaehlt, Some(p.quellen[0].id));
    assert_eq!(p.quellen[0].titel, "Steuerliste 1820");
    assert_eq!(p.fundstellen.len(), 5);
    assert_eq!(p.rueckgaengig_text(), Some("Tabelle importieren"));
    let m = a.meldung.clone().unwrap();
    assert!(!m.fehler);
    assert!(m.text.contains("5 Fundstellen"), "{}", m.text);
}

#[test]
fn ohne_titel_nicht_weiter() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = leeres_projekt(&dir);
    let _ = a.update(Message::TabelleGewaehlt(Some(vec![steuerliste()])));
    let _ = a.update(Message::ImpQuelleFeld(QuellenFeld::Titel, " ".into()));
    let _ = a.update(Message::ImpWeiter);
    assert_eq!(schritt(&a), Some(ImportSchritt::Quelle));
    assert!(a.meldung.clone().unwrap().fehler);
}

#[test]
fn falsche_zuordnung_bleibt_bei_den_spalten() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = leeres_projekt(&dir);
    let _ = a.update(Message::TabelleGewaehlt(Some(vec![steuerliste()])));
    let _ = a.update(Message::ImpWeiter);
    let _ = a.update(Message::ImpSpalte(2, Spalte::Ohne));
    let _ = a.update(Message::ImpWeiter);
    assert_eq!(schritt(&a), Some(ImportSchritt::Spalten));
    let m = a.meldung.clone().unwrap();
    assert!(m.fehler && m.text.contains("„Nachname“"), "{}", m.text);
}

#[test]
fn zuordnung_wirkt_in_der_vorschau() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = leeres_projekt(&dir);
    let _ = a.update(Message::TabelleGewaehlt(Some(vec![steuerliste()])));
    let _ = a.update(Message::ImpWeiter);
    let _ = a.update(Message::ImpBeginn(Beginn::Hausnummer));
    let _ = a.update(Message::ImpRolle("Steuerpflichtig".into()));
    let _ = a.update(Message::ImpWeiter);
    let imp = a.projekt().unwrap().tabellen_import.as_ref().unwrap();
    assert_eq!(
        imp.eintraege.len(),
        4,
        "leere Hausnummer gehört zum Eintrag davor"
    );
    assert_eq!(imp.eintraege[0].nennungen[0].rolle, "Steuerpflichtig");
    let _ = a.update(Message::ImpZurueck);
    assert_eq!(schritt(&a), Some(ImportSchritt::Spalten));
    let _ = a.update(Message::ImpDatenAb(0));
    let kopf = a
        .projekt()
        .unwrap()
        .tabellen_import
        .as_ref()
        .unwrap()
        .zuordnung
        .kopf;
    assert_eq!(kopf, 0, "Daten ab der ersten Zeile");
}

#[test]
fn abbrechen_laesst_das_projekt_unveraendert() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = leeres_projekt(&dir);
    let _ = a.update(Message::TabelleGewaehlt(Some(vec![steuerliste()])));
    klick(&mut a, "Abbrechen");
    let p = a.projekt().unwrap();
    assert!(p.tabellen_import.is_none());
    assert!(p.quellen.is_empty());
}

#[test]
fn brandkataster_wird_erkannt() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = leeres_projekt(&dir);
    let _ = a.update(Message::TabelleGewaehlt(Some(gemeinsam::ods())));
    let p = a.projekt().unwrap();
    assert!(p.tabellen_import.is_none(), "kein Assistent");
    assert_eq!(p.quellen.len(), 5);
    assert_eq!(p.rueckgaengig_text(), Some("Brandkataster importieren"));
    assert!(a.meldung.clone().unwrap().text.contains("Brandkataster"));
}

#[test]
fn mehrere_fremde_dateien_abgelehnt() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = leeres_projekt(&dir);
    let _ = a.update(Message::TabelleGewaehlt(Some(vec![
        steuerliste(),
        steuerliste(),
    ])));
    assert!(a.projekt().unwrap().tabellen_import.is_none());
    assert!(a.meldung.clone().unwrap().fehler);
}

#[test]
fn import_in_ein_volles_projekt() {
    let (_d, mut a) = gemeinsam::haselbronn();
    let _ = a.update(Message::DateiAnsicht);
    let n: Vec<Message> = {
        let mut ui = simulator(a.view());
        ui.click("Tabelle importieren …").unwrap();
        ui.into_messages().collect()
    };
    assert!(n.iter().any(|m| matches!(m, Message::TabelleImportieren)));
    let _ = a.update(Message::TabelleGewaehlt(Some(vec![steuerliste()])));
    assert!(!a.datei_offen, "Datei-Ansicht schließt sich");
    let _ = a.update(Message::ImpWeiter);
    let _ = a.update(Message::ImpWeiter);
    let _ = a.update(Message::ImpImportieren);
    assert_eq!(a.projekt().unwrap().quellen.len(), 6);
}

#[test]
fn import_aus_den_quellen_eines_projekts() {
    let (_d, mut a) = gemeinsam::haselbronn();
    let _ = a.update(Message::WorkspaceWaehlen(
        hausgeschichte_app::app::Workspace::Quellen,
    ));
    let vorher = a.projekt().unwrap().quellen.len();
    let n: Vec<Message> = {
        let mut ui = simulator(a.view());
        ui.click("Tabelle importieren").unwrap();
        ui.into_messages().collect()
    };
    assert!(n.iter().any(|m| matches!(m, Message::TabelleImportieren)));
    let _ = a.update(Message::TabelleGewaehlt(Some(vec![steuerliste()])));
    {
        let mut ui = simulator(a.view());
        let name = a.projekt().unwrap().name.clone();
        assert!(
            ui.find(format!("Neue Quelle im Projekt „{name}“").as_str())
                .is_ok(),
            "der Assistent sagt, wohin importiert wird"
        );
    }
    let _ = a.update(Message::ImpWeiter);
    let _ = a.update(Message::ImpWeiter);
    let _ = a.update(Message::ImpImportieren);
    let p = a.projekt().unwrap();
    assert_eq!(p.quellen.len(), vorher + 1);
    assert_eq!(p.workspace, hausgeschichte_app::app::Workspace::Quellen);
}

#[test]
fn tabelle_mit_gebaeuden_und_werten() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = leeres_projekt(&dir);
    let pfad = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../import-tabelle/tests/daten/brandversicherung.csv");
    let _ = a.update(Message::TabelleGewaehlt(Some(vec![pfad])));
    klick(&mut a, "Weiter");
    {
        let imp = a.projekt().unwrap().tabellen_import.as_ref().unwrap();
        assert_eq!(imp.zuordnung.spalten[2], Spalte::Gebaeude);
        assert_eq!(imp.zuordnung.spalten[3], Spalte::Wert);
        assert_eq!(imp.zuordnung.spalten[4], Spalte::WertNeu);
    }
    klick(&mut a, "Weiter zur Vorschau");
    assert_eq!(schritt(&a), Some(ImportSchritt::Vorschau));
    {
        let mut ui = simulator(a.view());
        assert!(
            ui.find("Gebäude: Wohnhaus 400 fl. (1850), Scheuer 1.200 → 1.500 (3. März 1852), Stallung (Nr. 306) ges. 70")
                .is_ok()
        );
        assert!(ui.find("Wert unklar: ges. 70").is_ok());
    }
    klick(&mut a, "Importieren");
    let m = a.meldung.clone().unwrap();
    assert!(!m.fehler, "{}", m.text);
    assert!(m.text.contains("6 Gebäudewerte"), "{}", m.text);
    let p = a.projekt().unwrap();
    let h = p.projekt.haus_ansicht("103").unwrap().unwrap();
    let g = &h.quellen[0].fundstellen[0].gebaeude;
    assert_eq!(g.len(), 2);
    assert_eq!((g[0].wert_fl, g[1].wert_fl), (Some(250), Some(300)));
}
