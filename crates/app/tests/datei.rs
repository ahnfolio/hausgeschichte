//! Aufgabe 4: Neues Projekt, Öffnen, Import, Export (ohne Dialoge, über die …Gewaehlt-Nachrichten).

use std::path::PathBuf;

use hausgeschichte_app::app::{App, Message, Tab};

fn ods() -> Vec<PathBuf> {
    let ordner = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../beispiel");
    let mut d: Vec<PathBuf> = std::fs::read_dir(ordner)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().contains("BVII"))
        .collect();
    d.sort();
    d
}

fn app(dir: &tempfile::TempDir) -> App {
    App::mit_zuletzt(Some(dir.path().join("zuletzt.json")))
}

#[test]
fn neues_projekt_oeffnet_tab_und_merkt_es() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(&dir);
    let pfad = dir.path().join("retzbach");
    let _ = a.update(Message::NeuesProjektGewaehlt(Some(pfad.clone())));
    let mit_endung = dir.path().join("retzbach.hausgeschichte");
    assert!(mit_endung.exists(), "Endung wird ergänzt");
    assert_eq!(a.tabs.len(), 2);
    assert_eq!(a.aktiv, 1);
    assert_eq!(a.projekt().unwrap().name, "Retzbach");
    assert_eq!(a.zuletzt, vec![mit_endung.clone()]);
    assert_eq!(
        hausgeschichte_app::zuletzt::laden(&dir.path().join("zuletzt.json")),
        vec![mit_endung]
    );
}

#[test]
fn abgebrochener_dialog_aendert_nichts() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(&dir);
    let _ = a.update(Message::NeuesProjektGewaehlt(None));
    let _ = a.update(Message::OeffnenGewaehlt(None));
    assert_eq!(a.tabs.len(), 1);
    assert!(a.meldung.is_none());
}

#[test]
fn dieselbe_datei_zweimal_oeffnen_wechselt_zum_tab() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(&dir);
    let pfad = dir.path().join("z.hausgeschichte");
    let _ = a.update(Message::NeuesProjektGewaehlt(Some(pfad.clone())));
    let _ = a.update(Message::DateiAnsicht);
    let _ = a.update(Message::OeffnenGewaehlt(Some(pfad)));
    assert_eq!(a.tabs.len(), 2, "kein zweiter Tab");
    assert_eq!(a.aktiv, 1);
    assert!(!a.datei_offen, "zurück im Projekt");
}

#[test]
fn fehlende_datei_meldet_und_bleibt_in_der_liste() {
    let dir = tempfile::tempdir().unwrap();
    let liste = dir.path().join("zuletzt.json");
    let weg = dir.path().join("weg.hausgeschichte");
    hausgeschichte_app::zuletzt::merken(&liste, &weg);
    let mut a = app(&dir);
    let _ = a.update(Message::ZuletztOeffnen(weg.clone()));
    let m = a.meldung.clone().expect("Meldung");
    assert!(m.fehler);
    assert!(m.text.contains("gibt es nicht"), "{}", m.text);
    assert_eq!(a.tabs.len(), 1);
    assert_eq!(a.zuletzt, vec![weg]);
}

#[test]
fn vorlage_importieren_und_zweiter_import_abgelehnt() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(&dir);
    let _ = a.update(Message::NeuesProjektGewaehlt(Some(
        dir.path().join("haselbronn.hausgeschichte"),
    )));
    let _ = a.update(Message::VorlageGewaehlt(Some(ods())));
    let m = a.meldung.clone().expect("Bilanz");
    assert!(!m.fehler, "{}", m.text);
    assert!(m.text.contains("825 Fundstellen"), "{}", m.text);
    let p = a.projekt().unwrap();
    assert_eq!(p.haeuser.len(), 165);
    assert_eq!(p.pruefen, 34);

    let _ = a.update(Message::VorlageGewaehlt(Some(ods())));
    let m = a.meldung.clone().unwrap();
    assert!(m.fehler);
    assert!(m.text.contains("schon Daten"), "{}", m.text);
    assert_eq!(a.projekt().unwrap().haeuser.len(), 165);
}

#[test]
fn export_schreibt_json() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(&dir);
    let _ = a.update(Message::NeuesProjektGewaehlt(Some(
        dir.path().join("z.hausgeschichte"),
    )));
    let _ = a.update(Message::VorlageGewaehlt(Some(ods())));
    let ziel = dir.path().join("haeuser");
    let _ = a.update(Message::ExportGewaehlt(Some(ziel)));
    let datei = dir.path().join("haeuser.json");
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&datei).unwrap()).unwrap();
    assert_eq!(json["format"], "hausgeschichte/1");
    assert_eq!(json["haeuser"].as_array().unwrap().len(), 165);
    assert!(!a.meldung.unwrap().fehler);
}

#[test]
fn tab_schliessen() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(&dir);
    let _ = a.update(Message::NeuesProjektGewaehlt(Some(
        dir.path().join("a.hausgeschichte"),
    )));
    let _ = a.update(Message::NeuesProjektGewaehlt(Some(
        dir.path().join("b.hausgeschichte"),
    )));
    assert_eq!(a.tabs.len(), 3);
    let _ = a.update(Message::TabSchliessen(2));
    assert_eq!(a.tabs.len(), 2);
    assert!(matches!(a.tabs[a.aktiv], Tab::Projekt(_)));
    assert_eq!(a.projekt().unwrap().name, "A");
}

#[test]
fn tabelle_importieren_ohne_projekt_legt_erst_eins_an() {
    use iced_test::simulator;
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(&dir);
    let nachrichten: Vec<Message> = {
        let mut ui = simulator(a.view());
        ui.click("Neu aus einer Tabelle …")
            .expect("anklickbar ohne Projekt");
        ui.into_messages().collect()
    };
    assert!(
        nachrichten
            .iter()
            .any(|m| matches!(m, Message::NeuAusTabelle)),
        "{nachrichten:?}"
    );
    for m in nachrichten {
        let _ = a.update(m);
    }
    let _ = a.update(Message::NeuesProjektGewaehlt(Some(
        dir.path().join("neu.hausgeschichte"),
    )));
    let m = a.meldung.clone().expect("Hinweis vor dem zweiten Dialog");
    assert!(!m.fehler);
    assert!(m.text.contains("Tabelle"), "{}", m.text);
}

#[test]
fn datei_bleibt_im_projekt_tab() {
    use iced_test::simulator;
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(&dir);
    let _ = a.update(Message::NeuesProjektGewaehlt(Some(
        dir.path().join("retzbach.hausgeschichte"),
    )));
    let _ = a.update(Message::DateiAnsicht);
    assert_eq!(a.aktiv, 1, "der Tab wechselt nicht");
    assert!(a.datei_offen);
    let nachrichten: Vec<Message> = {
        let mut ui = simulator(a.view());
        assert!(ui.find("Zurück zu Retzbach").is_ok());
        assert!(ui.find("Retzbach").is_ok(), "Karte des offenen Projekts");
        ui.click("Tabelle importieren …").expect("anklickbar");
        ui.into_messages().collect()
    };
    assert!(
        nachrichten
            .iter()
            .any(|m| matches!(m, Message::TabelleImportieren)),
        "importiert in dieses Projekt: {nachrichten:?}"
    );
    let _ = a.update(Message::ZurueckZumProjekt);
    assert!(!a.datei_offen);
    assert_eq!(a.aktiv, 1);
}

#[test]
fn import_aus_der_datei_ansicht_zeigt_danach_die_haeuser() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(&dir);
    let _ = a.update(Message::NeuesProjektGewaehlt(Some(
        dir.path().join("z.hausgeschichte"),
    )));
    let _ = a.update(Message::DateiAnsicht);
    let _ = a.update(Message::VorlageGewaehlt(Some(ods())));
    assert!(!a.datei_offen, "Datei-Ansicht schließt sich");
    assert!(!a.meldung.clone().unwrap().fehler);
    assert!(!a.projekt().unwrap().haeuser.is_empty());
}

/// Projektdatei, wie sie Version 0.3.0 schreibt (Schema 5).
fn datei_mit_schema_5(pfad: &std::path::Path) {
    let conn = rusqlite::Connection::open(pfad).unwrap();
    for sql in [
        include_str!("../../kern/src/schema/0001_grundmodell.sql"),
        include_str!("../../kern/src/schema/0002_zaehlungen.sql"),
        include_str!("../../kern/src/schema/0003_personen_verschieden.sql"),
        include_str!("../../kern/src/schema/0004_karten.sql"),
        include_str!("../../kern/src/schema/0005_regeln.sql"),
    ] {
        conn.execute_batch(sql).unwrap();
    }
    conn.pragma_update(None, "user_version", 5).unwrap();
}

#[test]
fn umstellung_wird_einmal_gemeldet() {
    let dir = tempfile::tempdir().unwrap();
    let pfad = dir.path().join("Zellingen.hausgeschichte");
    datei_mit_schema_5(&pfad);
    let mut a = app(&dir);
    let _ = a.update(Message::OeffnenGewaehlt(Some(pfad.clone())));
    assert!(a.projekt().is_some());
    let m = a.meldung.clone().expect("Meldung");
    assert!(!m.fehler);
    assert_eq!(
        m.text,
        "Projektdatei umgestellt. Der vorherige Stand liegt daneben als \
         Zellingen.vor-schema-12.hausgeschichte."
    );
    let mut a = app(&dir);
    let _ = a.update(Message::OeffnenGewaehlt(Some(pfad)));
    assert!(a.projekt().is_some());
    assert!(a.meldung.is_none());
}

#[test]
fn beispiel_ist_eine_eigene_kopie_und_wird_nie_ueberschrieben() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(&dir);
    a.beispiel_ordner = vec![dir.path().join("Dokumente/Hausgeschichte")];
    let _ = a.update(Message::BeispielOeffnen);
    let p = a.projekt().expect("offen");
    assert_eq!(p.name, "Beispiel Haselbronn");
    assert!(p.haeuser.len() > 100 && p.quellen.len() == 6 && p.pruefen > 0);
    assert!(
        p.projekt.umstellung_meldung().is_none(),
        "Schema veraltet: beispiel/projekt.sh"
    );
    let pfad = p.pfad.clone();
    let m = a.meldung.clone().unwrap();
    assert!(!m.fehler && m.text.contains("eigene Kopie"), "{}", m.text);

    // Darin arbeiten, schließen, wieder öffnen: Die Änderung ist noch da.
    let pr = &mut a.projekt_mut().unwrap().projekt;
    pr.zaehlung_anlegen("Meine Zählung", None, None).unwrap();
    let _ = a.update(Message::BeispielOeffnen);
    assert_eq!(a.tabs.len(), 2, "kein zweiter Tab");
    let _ = a.update(Message::AktivenTabSchliessen);
    let _ = a.update(Message::BeispielOeffnen);
    assert!(a.meldung.clone().unwrap().text.contains("von vorher"));
    let z = a.projekt().unwrap().projekt.zaehlungen().unwrap();
    assert!(z.iter().any(|z| z.name == "Meine Zählung"));

    // Gelöscht: wieder frisch.
    let _ = a.update(Message::AktivenTabSchliessen);
    std::fs::remove_file(&pfad).unwrap();
    let _ = a.update(Message::BeispielOeffnen);
    assert!(a.meldung.clone().unwrap().text.contains("eigene Kopie"));
}

#[test]
fn beispiel_weicht_aus_wenn_der_erste_ordner_nicht_geht() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(&dir);
    let _ = a.update(Message::BeispielOeffnen);
    assert!(a.meldung.clone().unwrap().fehler, "kein Ordner");
    // Eine Datei an der Stelle des Ordners
    let zu = dir.path().join("zu");
    std::fs::write(&zu, "x").unwrap();
    a.beispiel_ordner = vec![zu.join("Hausgeschichte"), dir.path().join("sonst")];
    let _ = a.update(Message::BeispielOeffnen);
    assert!(
        a.projekt()
            .unwrap()
            .pfad
            .starts_with(dir.path().join("sonst"))
    );
}
