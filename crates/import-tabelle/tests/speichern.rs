//! Einträge als Quelle mit Fundstellen ins Projekt speichern.

use std::path::PathBuf;

use import_tabelle::{eintraege, lesen, speichern, vorschlag};
use kern::{NeueQuelle, Projekt};

fn steuerliste() -> Vec<import_tabelle::Eintrag> {
    let pfad = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/daten/steuerliste.csv");
    let t = lesen(&pfad).unwrap();
    eintraege(&t, &vorschlag(&t)).unwrap()
}

fn quelle() -> NeueQuelle {
    NeueQuelle {
        titel: "Steuerliste 1820".into(),
        archiv: Some("Gemeindearchiv Zellingen".into()),
        ..Default::default()
    }
}

#[test]
fn speichert_quelle_fundstellen_und_personen() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = Projekt::neu(&dir.path().join("t.hausgeschichte")).unwrap();
    let z = speichern(&mut p, &quelle(), None, &steuerliste()).unwrap();
    assert_eq!(z.fundstellen, 5);
    assert_eq!(z.pruefen, 2);
    assert_eq!(z.haeuser, 2);
    assert_eq!(z.personen, 5);
    assert_eq!(z.quelle, p.quellen_info().unwrap()[0].id);
    assert!(import_tabelle::brandkataster(&[PathBuf::from(
        "Brandkataster BVII 4 1817 bis 1871.ods"
    )]));
    assert!(!import_tabelle::brandkataster(&[PathBuf::from(
        "steuerliste.csv"
    )]));
    assert!(!import_tabelle::brandkataster(&[]));

    let q = &p.quellen_info().unwrap()[0];
    assert_eq!(q.titel, "Steuerliste 1820");
    assert_eq!(q.fundstellen, 5);
    assert_eq!(q.typ.as_deref(), Some("Tabelle"));

    let h = p.haus_ansicht("12").unwrap().unwrap();
    let f = &h.quellen[0].fundstellen[0];
    assert_eq!(f.angabe, "S. 3");
    assert_eq!(f.zeilen, Some((2, 2)));
    assert_eq!(f.original, ["12\tS. 3\tJohann Adam Kraus\tHäcker\t1820"]);
    let n = &f.nennungen[0];
    assert_eq!(n.name(), "Johann Adam Kraus");
    assert_eq!(n.beruf.as_deref(), Some("Häcker"));
    assert_eq!(n.jahr, Some(1820));
    assert_eq!(n.rolle, "Genannt");

    let pruef = p.pruef_ids(None).unwrap();
    assert_eq!(pruef.len(), 2);
    let f = p.fundstelle(pruef[0]).unwrap().unwrap();
    assert!(f.status_pruefen);
    assert!(p.haus_ansicht("13 ½").unwrap().is_some());
}

#[test]
fn zweiter_import_fuegt_eine_quelle_hinzu() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = Projekt::neu(&dir.path().join("t.hausgeschichte")).unwrap();
    speichern(&mut p, &quelle(), None, &steuerliste()).unwrap();
    let z = speichern(
        &mut p,
        &NeueQuelle {
            titel: "Steuerliste 1821".into(),
            ..Default::default()
        },
        None,
        &steuerliste(),
    )
    .unwrap();
    assert_eq!(z.fundstellen, 5);
    assert_eq!(p.quellen_info().unwrap().len(), 2);
    let h = p.haus_ansicht("12").unwrap().unwrap();
    let kraus: Vec<i64> = h
        .quellen
        .iter()
        .flat_map(|q| &q.fundstellen)
        .flat_map(|f| &f.nennungen)
        .filter(|n| n.name() == "Johann Adam Kraus")
        .map(|n| n.person_id)
        .collect();
    assert_eq!(kraus.len(), 2);
    assert_eq!(kraus[0], kraus[1], "dieselbe Person im selben Haus");
}

#[test]
fn ohne_titel_und_ohne_eintraege_nichts() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = Projekt::neu(&dir.path().join("t.hausgeschichte")).unwrap();
    let ohne_titel = NeueQuelle {
        titel: " ".into(),
        ..Default::default()
    };
    assert!(speichern(&mut p, &ohne_titel, None, &steuerliste()).is_err());
    assert!(speichern(&mut p, &quelle(), None, &[]).is_err());
    assert!(p.ist_leer().unwrap());
}

#[test]
fn in_eigene_zaehlung() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = Projekt::neu(&dir.path().join("t.hausgeschichte")).unwrap();
    speichern(&mut p, &quelle(), None, &steuerliste()).unwrap();
    let neu = p.zaehlung_anlegen("Zählung 1830", None, None).unwrap();
    speichern(
        &mut p,
        &NeueQuelle {
            titel: "Liste 1830".into(),
            ..Default::default()
        },
        Some(neu),
        &steuerliste(),
    )
    .unwrap();
    let alt = p.zaehlungen().unwrap()[0].id;
    assert_eq!(p.haeuser_kurz_in(alt).unwrap().len(), 2);
    assert_eq!(
        p.haeuser_kurz_in(neu).unwrap().len(),
        2,
        "12 und 13 ½ auch in der neuen"
    );
    let h = p.haus_ansicht_in(neu, "12").unwrap().unwrap();
    assert_eq!(h.quellen.len(), 1);
    assert_eq!(h.quellen[0].quelle.titel, "Liste 1830");
}
