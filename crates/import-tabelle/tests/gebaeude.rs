//! Gebäude und Werte aus einer Tabelle: Spalten erkennen, Folgezeilen, Prüfgründe, speichern.

use std::path::PathBuf;

use import_tabelle::{Beginn, Spalte, eintraege, lesen, speichern, vorschlag};
use kern::{NeueQuelle, Projekt};

fn tabelle() -> import_tabelle::Tabelle {
    lesen(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/daten/brandversicherung.csv"))
        .unwrap()
}

#[test]
fn kopfzeile_mit_gebaeudespalten() {
    let z = vorschlag(&tabelle());
    assert_eq!(z.kopf, 2);
    assert_eq!(
        z.spalten,
        [
            Spalte::Hausnummer,
            Spalte::Name,
            Spalte::Gebaeude,
            Spalte::Wert,
            Spalte::WertNeu,
            Spalte::Datum
        ]
    );
    for (wort, s) in [
        ("Gebäude", Spalte::Gebaeude),
        ("Gebäudeart", Spalte::Gebaeude),
        ("Wert", Spalte::Wert),
        ("Versicherungswert", Spalte::Wert),
        ("Brandversicherung", Spalte::Wert),
        ("Anschlag", Spalte::Wert),
        ("Neuer Wert", Spalte::WertNeu),
    ] {
        assert_eq!(Spalte::aus_ueberschrift(wort), s, "{wort}");
    }
}

#[test]
fn folgezeilen_mit_gebaeuden_gehoeren_zum_eintrag() {
    let t = tabelle();
    let z = vorschlag(&t);
    assert_eq!(z.beginn, Beginn::JedeZeile);
    let e = eintraege(&t, &z).unwrap();
    assert_eq!(e.len(), 3, "{e:#?}");

    let g = &e[0].gebaeude;
    assert_eq!(e[0].zeilen, (3, 5));
    assert_eq!(g.len(), 3);
    assert_eq!(
        (g[0].art.as_str(), g[0].wert.as_str()),
        ("Wohnhaus", "400 fl.")
    );
    assert_eq!(g[0].datum, "1850");
    assert_eq!(
        (
            g[1].art.as_str(),
            g[1].wert.as_str(),
            g[1].wert_neu.as_str()
        ),
        ("Scheuer", "1.200", "1.500")
    );
    assert_eq!(g[1].datum, "3. März 1852");
    assert_eq!(g[2].art, "Stallung (Nr. 306)");
    assert_eq!(e[0].pruefgruende, ["Wert unklar: ges. 70"]);
    assert_eq!(e[0].nennungen.len(), 1);
    assert_eq!(e[0].nennungen[0].jahr, Some(1850));

    // Wert ohne Gebäudeart: Neuschätzung des vorigen Gebäudes
    let g = &e[1].gebaeude;
    assert_eq!(g.len(), 1);
    assert_eq!((g[0].wert.as_str(), g[0].wert_neu.as_str()), ("250", "300"));
    assert!(e[1].pruefgruende.is_empty(), "{:?}", e[1].pruefgruende);

    assert!(e[2].gebaeude.is_empty());
    assert_eq!(e[2].pruefgruende, ["Wert ohne Gebäude: 80"]);
}

#[test]
fn gebaeude_werden_gespeichert() {
    let t = tabelle();
    let e = eintraege(&t, &vorschlag(&t)).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut p = Projekt::neu(&dir.path().join("t.hausgeschichte")).unwrap();
    let z = speichern(
        &mut p,
        &NeueQuelle {
            titel: "Brandversicherung 1850".into(),
            von: Some(1850),
            ..Default::default()
        },
        None,
        &e,
    )
    .unwrap();
    assert_eq!(z.gebaeude, 6, "Neuschätzungen sind eigene Zeilen");
    let h = p.haus_ansicht("102").unwrap().unwrap();
    let g = &h.quellen[0].fundstellen[0].gebaeude;
    let werte: Vec<(&str, Option<i64>, Option<i32>)> = g
        .iter()
        .map(|g| (g.bezeichnung.as_str(), g.wert_fl, g.jahr))
        .collect();
    assert_eq!(
        werte,
        [
            ("Wohnhaus", Some(400), Some(1850)),
            ("Scheuer", Some(1200), None),
            ("Scheuer", Some(1500), Some(1852)),
            ("Stallung (Nr. 306)", None, None),
        ]
    );
    let w = kern::wertgeschichte(&h);
    // „ges. 70“ ist unklar: Die Stelle zählt erst, wenn sie geprüft ist
    assert!(w.quellen[0].unsicher);
    assert_eq!(w.quellen[0].summe, [0, 0]);
    p.als_geprueft(h.quellen[0].fundstellen[0].id).unwrap();
    let h = p.haus_ansicht("102").unwrap().unwrap();
    let w = kern::wertgeschichte(&h);
    assert_eq!(w.quellen[0].summe, [1600, 1900]);
    assert!(!w.quellen[0].vollstaendig);
}
