//! Spalten zuordnen und Einträge bilden.

use std::path::PathBuf;

use import_tabelle::{Beginn, Spalte, Zuordnung, eintraege, lesen, vorschlag};

fn daten(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/daten")
        .join(name)
}

fn csv(text: &str) -> import_tabelle::Tabelle {
    let dir = tempfile::tempdir().unwrap();
    let pfad = dir.path().join("t.csv");
    std::fs::write(&pfad, text).unwrap();
    lesen(&pfad).unwrap()
}

#[test]
fn vorschlag_aus_der_kopfzeile() {
    let t = lesen(&daten("steuerliste.csv")).unwrap();
    let z = vorschlag(&t);
    assert_eq!(z.kopf, 1);
    assert_eq!(
        z.spalten,
        [
            Spalte::Hausnummer,
            Spalte::Stelle,
            Spalte::Name,
            Spalte::Beruf,
            Spalte::Jahr,
            Spalte::Bemerkung
        ]
    );
    assert_eq!(z.beginn, Beginn::JedeZeile);
}

#[test]
fn ohne_kopfzeile_kein_vorschlag() {
    let t = csv("12;Anna Graus\n13;Peter Faber\n");
    let z = vorschlag(&t);
    assert_eq!(z.kopf, 0);
    assert_eq!(z.spalten, [Spalte::Ohne, Spalte::Ohne]);
}

#[test]
fn jede_zeile_ein_eintrag() {
    let t = lesen(&daten("steuerliste.csv")).unwrap();
    let e = eintraege(&t, &vorschlag(&t)).unwrap();
    assert_eq!(e.len(), 5);

    assert_eq!(e[0].zeilen, (2, 2));
    assert_eq!(e[0].haus.as_deref(), Some("12"));
    assert_eq!(e[0].stelle, "S. 3");
    assert_eq!(e[0].original, "12\tS. 3\tJohann Adam Kraus\tHäcker\t1820");
    let n = &e[0].nennungen[0];
    assert_eq!(
        (n.vorname.as_str(), n.nachname.as_str()),
        ("Johann Adam", "Kraus")
    );
    assert_eq!(n.beruf.as_deref(), Some("Häcker"));
    assert_eq!(n.jahr, Some(1820));
    assert_eq!(n.rolle, "Genannt");
    assert_eq!(n.name_original, "Johann Adam Kraus");
    assert!(e[0].pruefgruende.is_empty(), "{:?}", e[0].pruefgruende);

    assert_eq!(e[1].bemerkung.as_deref(), Some("Witwe"));

    assert_eq!(e[2].haus.as_deref(), Some("13 ½"));
    assert_eq!(e[2].nennungen[0].jahr, None);
    assert_eq!(e[2].pruefgruende, ["Zeile 4: Jahr „18x0“ nicht erkannt"]);

    assert_eq!(e[3].haus, None, "leere Hausnummer");
    assert!(e[3].pruefgruende.is_empty());
    assert_eq!(e[3].nennungen[0].vorname, "");
    assert_eq!(e[3].nennungen[0].nachname, "Gemeinde");

    assert_eq!(e[4].haus, None);
    assert_eq!(e[4].pruefgruende, ["Hausnummer „Kirche“ nicht erkannt"]);
}

#[test]
fn xlsx_bruch_wird_hausnummer() {
    let t = lesen(&daten("steuerliste.xlsx")).unwrap();
    let e = eintraege(&t, &vorschlag(&t)).unwrap();
    assert_eq!(e[2].haus.as_deref(), Some("13 ½"));
    assert!(
        e[2].pruefgruende.iter().all(|g| !g.contains("Hausnummer")),
        "{:?}",
        e[2].pruefgruende
    );
}

#[test]
fn eintrag_beginnt_bei_hausnummer() {
    let t = csv("Nr;Name;Beruf\n5;Anton Günter;Müller\n;Wilhelm Günter;\n;;Häcker\n7;Eva Graus;\n");
    let z = Zuordnung {
        beginn: Beginn::Hausnummer,
        ..vorschlag(&t)
    };
    assert_eq!(z.spalten, [Spalte::Hausnummer, Spalte::Name, Spalte::Beruf]);
    let e = eintraege(&t, &z).unwrap();
    assert_eq!(e.len(), 2);
    assert_eq!(e[0].zeilen, (2, 4));
    assert_eq!(e[0].stelle, "Zeilen 2–4");
    assert_eq!(e[0].haus.as_deref(), Some("5"));
    let namen: Vec<String> = e[0].nennungen.iter().map(|n| n.nachname.clone()).collect();
    assert_eq!(namen, ["Günter", "Günter"]);
    assert_eq!(e[0].pruefgruende, ["Zeile 4 ohne Namen: „Häcker“"]);
    assert_eq!(e[0].original.lines().count(), 3);
    assert_eq!(e[1].stelle, "Zeile 5");
}

#[test]
fn zeilen_vor_der_ersten_hausnummer() {
    let t = csv("Nr;Name\n;Anna Graus\n5;Anton Günter\n");
    let z = Zuordnung {
        beginn: Beginn::Hausnummer,
        ..vorschlag(&t)
    };
    let e = eintraege(&t, &z).unwrap();
    assert_eq!(e.len(), 2);
    assert_eq!(e[0].haus, None);
    assert_eq!(e[0].pruefgruende, ["vor der ersten Hausnummer"]);
}

#[test]
fn vorname_nachname_rolle_und_datum() {
    let t = csv(
        "Vorname;Nachname;Rolle;Datum\nAnna;Graus;Taufe;3. Jenner 1820\nPeter;Faber;;1820/21\n",
    );
    let z = Zuordnung {
        standard_rolle: "Pate".into(),
        ..vorschlag(&t)
    };
    assert_eq!(
        z.spalten,
        [
            Spalte::Vorname,
            Spalte::Nachname,
            Spalte::Rolle,
            Spalte::Datum
        ]
    );
    let e = eintraege(&t, &z).unwrap();
    let n = &e[0].nennungen[0];
    assert_eq!(n.rolle, "Taufe");
    assert_eq!(n.datum_text.as_deref(), Some("3. Jenner 1820"));
    assert_eq!(n.datum.as_deref(), Some("1820-01-03"));
    assert_eq!(n.jahr, Some(1820));
    assert_eq!(n.name_original, "Anna Graus");
    assert_eq!(
        e[1].nennungen[0].rolle, "Pate",
        "Rolle, wenn die Zelle leer ist"
    );
    assert_eq!(e[1].nennungen[0].jahr, None);
    assert_eq!(
        e[1].pruefgruende,
        ["Zeile 3: Datum „1820/21“ ohne eindeutiges Jahr"]
    );
}

#[test]
fn nachname_komma_vorname() {
    let t = csv("Name\nKraus, Johann Adam\n");
    let e = eintraege(&t, &vorschlag(&t)).unwrap();
    let n = &e[0].nennungen[0];
    assert_eq!(
        (n.vorname.as_str(), n.nachname.as_str()),
        ("Johann Adam", "Kraus")
    );
}

#[test]
fn zuordnung_wird_geprueft() {
    let t = csv("A;B\n1;2\n");
    let ohne_name = Zuordnung {
        spalten: vec![Spalte::Hausnummer, Spalte::Beruf],
        ..vorschlag(&t)
    };
    assert!(
        eintraege(&t, &ohne_name)
            .unwrap_err()
            .contains("„Nachname“")
    );
    let doppelt = Zuordnung {
        spalten: vec![Spalte::Name, Spalte::Name],
        ..vorschlag(&t)
    };
    let f = eintraege(&t, &doppelt).unwrap_err();
    assert!(f.contains("A und B"), "{f}");
    let block_ohne_haus = Zuordnung {
        spalten: vec![Spalte::Name, Spalte::Ohne],
        beginn: Beginn::Hausnummer,
        ..vorschlag(&t)
    };
    assert!(
        eintraege(&t, &block_ohne_haus)
            .unwrap_err()
            .contains("Hausnummer")
    );
}

#[test]
fn haus_mit_weiterer_nummer() {
    let t = csv(
        "Nr;Name\n330 1/9;Anna Graus\n151 206;Peter Faber\n4 u. 5;Eva Kraus\n330 ¼;Hans Kraus\n",
    );
    let e = eintraege(&t, &vorschlag(&t)).unwrap();
    assert_eq!(e[0].haus.as_deref(), Some("330"));
    assert_eq!(e[0].bemerkung.as_deref(), Some("weitere Nummer: 1/9"));
    assert!(e[0].pruefgruende.is_empty(), "{:?}", e[0].pruefgruende);
    // zwei ganze Zahlen: zwei Häuser oder Haus und Besitznummer, bleibt zu prüfen
    assert_eq!(e[1].haus, None);
    assert_eq!(e[1].pruefgruende, ["Hausnummer „151 206“ nicht erkannt"]);
    assert_eq!(e[2].haus.as_deref(), Some("4/5"));
    assert_eq!(e[3].haus.as_deref(), Some("330 ¼"));
}

#[test]
fn besitznummer_allein_ist_kein_haus() {
    let t = csv("Nr;Name\n1/246;Anna Graus\n186/7;Peter Faber\n");
    let e = eintraege(&t, &vorschlag(&t)).unwrap();
    assert_eq!(e[0].haus, None);
    assert_eq!(e[0].bemerkung.as_deref(), Some("weitere Nummer: 1/246"));
    assert!(e[0].pruefgruende.is_empty(), "{:?}", e[0].pruefgruende);
    assert_eq!(e[1].haus.as_deref(), Some("186/187"));
}

/// Zuordnungsregeln: „und“ (gemeinsam), „nun“ (Nachfolger), „abg. 1805“ (Bemerkung).
#[test]
fn zuordnungsregeln_im_eintrag() {
    use kern::Folge;
    let t = csv(
        "Haus;Name\n12;Joseph Hepp\n;und\n;Joseph Miltenberger\n;nun Adam Reusner\n;Johann Scheiner\n;abg. 1805\n13;Anna Graus und\n;Peter Faber\n",
    );
    let mut z = vorschlag(&t);
    z.spalten = vec![Spalte::Hausnummer, Spalte::Name];
    z.kopf = 1;
    z.beginn = Beginn::Hausnummer;
    let e = eintraege(&t, &z).unwrap();
    assert_eq!(e.len(), 2);
    let namen: Vec<(String, Option<Folge>)> = e[0]
        .nennungen
        .iter()
        .map(|n| (format!("{} {}", n.vorname, n.nachname), n.folge))
        .collect();
    assert_eq!(
        namen,
        [
            ("Joseph Hepp".to_string(), None),
            ("Joseph Miltenberger".to_string(), Some(Folge::Gemeinsam)),
            ("Adam Reusner".to_string(), Some(Folge::Nachfolger)),
            ("Johann Scheiner".to_string(), None),
        ]
    );
    assert_eq!(e[0].bemerkung.as_deref(), Some("abgegangen 1805"));
    assert_eq!(e[1].nennungen[0].nachname, "Graus");
    assert_eq!(e[1].nennungen[1].folge, Some(Folge::Gemeinsam));
    assert!(e.iter().all(|x| x.pruefgruende.is_empty()), "{e:?}");
}
