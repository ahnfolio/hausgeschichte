//! Lesen von .csv, .ods und .xlsx in dieselbe Tabelle.

use std::path::PathBuf;

use import_tabelle::lesen;

fn daten(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/daten")
        .join(name)
}

fn texte(t: &import_tabelle::Tabelle) -> Vec<Vec<String>> {
    t.zeilen.iter().map(|z| z.zellen.clone()).collect()
}

#[test]
fn csv_ods_und_xlsx_ergeben_dasselbe() {
    let csv = lesen(&daten("steuerliste.csv")).unwrap();
    assert_eq!(csv.zeilen.len(), 6);
    assert_eq!(csv.zeilen[0].zellen[0], "Hs.-Nr.");
    assert_eq!(
        csv.zeilen[1].zellen,
        ["12", "S. 3", "Johann Adam Kraus", "Häcker", "1820"]
    );
    assert_eq!(csv.zeilen[3].zellen[0], "13 1/2");
    assert_eq!(csv.zeilen[1].nr, 2, "Zeilennummer wie in der Tabelle");
    let ods = lesen(&daten("steuerliste.ods")).unwrap();
    assert_eq!(texte(&ods), texte(&csv), "ODS liefert den angezeigten Text");
    // Excel speichert „13 1/2“ als Zahl 13,5 mit Bruch-Format; calamine gibt nur die Zahl.
    // Die Hausnummer-Spalte macht daraus wieder 13 ½ (siehe eintraege.rs).
    let xlsx = lesen(&daten("steuerliste.xlsx")).unwrap();
    let mut erwartet = texte(&csv);
    erwartet[3][0] = "13.5".into();
    assert_eq!(texte(&xlsx), erwartet);
    assert_eq!(xlsx.zeilen[5].nr, 6);
}

#[test]
fn csv_aus_deutschem_excel() {
    let dir = tempfile::tempdir().unwrap();
    let pfad = dir.path().join("liste.csv");
    // Windows-1252: „ä“ = 0xE4, „ß“ = 0xDF; Anführungszeichen mit Semikolon darin; leere Zeile
    let mut bytes =
        b"Name;Bemerkung\r\nJ\xe4ger;\"Wei\xdf; alt\"\r\n\r\n\"Kraus \"\"der Junge\"\"\";\r\n"
            .to_vec();
    bytes.extend_from_slice(b"Faber;\"zwei\nZeilen\"\r\n");
    std::fs::write(&pfad, bytes).unwrap();
    let t = lesen(&pfad).unwrap();
    assert_eq!(
        texte(&t),
        vec![
            vec!["Name".to_string(), "Bemerkung".into()],
            vec!["Jäger".into(), "Weiß; alt".into()],
            vec!["Kraus \"der Junge\"".into()],
            vec!["Faber".into(), "zwei\nZeilen".into()],
        ]
    );
    assert_eq!(t.zeilen[2].nr, 4, "leere Zeile mitgezählt");
}

#[test]
fn csv_mit_komma_und_bom() {
    let dir = tempfile::tempdir().unwrap();
    let pfad = dir.path().join("liste.csv");
    std::fs::write(&pfad, "\u{feff}Haus,Name\n7,Anna Graus\n").unwrap();
    let t = lesen(&pfad).unwrap();
    assert_eq!(
        texte(&t),
        vec![
            vec!["Haus".to_string(), "Name".into()],
            vec!["7".into(), "Anna Graus".into()]
        ]
    );
}

#[test]
fn unbekannte_endung() {
    let r = lesen(&daten("gibt-es-nicht.pdf"));
    assert!(r.unwrap_err().contains(".ods, .xlsx oder .csv"));
}
