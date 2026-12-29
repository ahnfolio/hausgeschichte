//! Die Kommandozeile von außen: Ablauf, Abbrüche, unveränderte Dateien.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn hg(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_hausgeschichte"))
        .args(args)
        .output()
        .unwrap()
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

fn ods_dateien() -> Vec<String> {
    let ordner = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../beispiel");
    let mut d: Vec<String> = std::fs::read_dir(ordner)
        .unwrap()
        .map(|e| e.unwrap().path().to_string_lossy().into_owned())
        .filter(|p| p.contains("BVII"))
        .collect();
    d.sort();
    d
}

fn importieren(projekt: &Path, dateien: &[String]) -> Output {
    let mut args = vec!["import", "brandkataster", projekt.to_str().unwrap()];
    args.extend(dateien.iter().map(String::as_str));
    hg(&args)
}

#[test]
fn ablauf() {
    let dir = tempfile::tempdir().unwrap();
    let projekt = dir.path().join("z.hausgeschichte");
    let ziel = dir.path().join("haeuser.json");
    let neu = hg(&["neu", projekt.to_str().unwrap()]);
    assert!(neu.status.success(), "{}", text(&neu.stderr));
    assert!(text(&neu.stdout).contains("Projekt angelegt"));

    let imp = importieren(&projekt, &ods_dateien());
    assert!(imp.status.success(), "{}", text(&imp.stderr));
    let bilanz = text(&imp.stdout);
    assert!(bilanz.contains("Brandkataster B VII 4: "), "{bilanz}");
    assert!(bilanz.contains("Fundstellen"), "{bilanz}");
    assert!(bilanz.contains("Häuser: "), "{bilanz}");

    let vorher = datei_stand(&projekt);
    let pr = hg(&["pruefen", projekt.to_str().unwrap()]);
    assert!(pr.status.success());
    assert!(
        text(&pr.stdout)
            .trim_end()
            .ends_with("Fundstellen zu prüfen")
    );
    let arten = hg(&["pruefen", projekt.to_str().unwrap(), "--arten"]);
    assert!(arten.status.success(), "{}", text(&arten.stderr));
    let arten = text(&arten.stdout);
    assert!(arten.contains("Zeile nicht zugeordnet ("), "{arten}");
    assert!(
        arten.contains("Regeln: Zeile als Bemerkung übernehmen, Deutung bestätigen"),
        "{arten}"
    );
    assert!(
        arten.trim_end().ends_with("Arten von Prüfgründen"),
        "{arten}"
    );

    let ex = hg(&["export", projekt.to_str().unwrap(), ziel.to_str().unwrap()]);
    assert!(ex.status.success(), "{}", text(&ex.stderr));
    assert!(text(&ex.stdout).contains("Häuser exportiert nach"));
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&ziel).unwrap()).unwrap();
    assert_eq!(json["format"], "hausgeschichte/1");
    let erzeugt = json["erzeugt"].as_str().unwrap();
    assert!(
        erzeugt.len() == 20 && erzeugt.ends_with('Z') && erzeugt.starts_with("20"),
        "{erzeugt}"
    );
    assert!(
        datei_stand(&projekt) == vorher,
        "pruefen und export ändern die Datei nicht"
    );
}

/// Inhalt und Änderungszeit einer Datei.
fn datei_stand(pfad: &Path) -> (Vec<u8>, std::time::SystemTime) {
    (
        std::fs::read(pfad).unwrap(),
        std::fs::metadata(pfad).unwrap().modified().unwrap(),
    )
}

/// Projektdatei auf Schema 3 (vor Karten und Regeln), wie sie ältere Versionen schreiben.
fn datei_mit_schema_3(pfad: &Path) {
    let conn = rusqlite::Connection::open(pfad).unwrap();
    for (version, sql) in [
        (
            1,
            include_str!("../../kern/src/schema/0001_grundmodell.sql"),
        ),
        (2, include_str!("../../kern/src/schema/0002_zaehlungen.sql")),
        (
            3,
            include_str!("../../kern/src/schema/0003_personen_verschieden.sql"),
        ),
    ] {
        conn.execute_batch(sql).unwrap();
        conn.pragma_update(None, "user_version", version).unwrap();
    }
    conn.execute_batch(
        "INSERT INTO sources (id, titel, signatur) VALUES (1, 'Brandkataster', 'B VII 4');
         INSERT INTO houses (id, hausnummer, sortierung) VALUES (1, '12', 12);
         INSERT INTO citations (id, source_id, haus_id, angabe, status, pruefgrund)
             VALUES (1, 1, 1, 'Hans Müller', 'pruefen', 'Zeile nicht zugeordnet');
         INSERT INTO persons (id, vorname, nachname) VALUES (1, 'Hans', 'Müller');
         INSERT INTO events (id, person_id, haus_id, typ, jahr) VALUES (1, 1, 1, 'besitz', 1830);
         INSERT INTO event_citations (event_id, citation_id) VALUES (1, 1);",
    )
    .unwrap();
}

#[test]
fn lesende_befehle_aendern_alte_datei_nicht() {
    let dir = tempfile::tempdir().unwrap();
    let projekt = dir.path().join("alt.hausgeschichte");
    let ziel = dir.path().join("haeuser.json");
    datei_mit_schema_3(&projekt);
    let vorher = datei_stand(&projekt);
    let p = projekt.to_str().unwrap();

    let ex = hg(&["export", p, ziel.to_str().unwrap()]);
    assert!(ex.status.success(), "{}", text(&ex.stderr));
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&ziel).unwrap()).unwrap();
    assert_eq!(json["haeuser"].as_array().unwrap().len(), 1, "{json}");
    assert_eq!(json["quellen"][0]["titel"], "Brandkataster", "{json}");

    for args in [
        vec!["pruefen", p],
        vec!["pruefen", p, "--namen"],
        vec!["pruefen", p, "--arten"],
        vec!["folge", p, "12"],
        vec!["werte", p, "12"],
        vec!["personen", p],
        vec!["person", p, "1"],
        vec!["karten", p],
        vec!["regeln", p],
        vec!["zaehlung", p],
        vec!["quelle", p, "B VII 4"],
    ] {
        let o = hg(&args);
        assert!(o.status.success(), "{args:?}: {}", text(&o.stderr));
        assert!(datei_stand(&projekt) == vorher, "{args:?} ändert die Datei");
    }
    let stand: i64 = rusqlite::Connection::open(&projekt)
        .unwrap()
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(stand, 3);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[test]
fn lesen_aus_neuerer_version_bricht_ab() {
    let dir = tempfile::tempdir().unwrap();
    let projekt = dir.path().join("zukunft.hausgeschichte");
    rusqlite::Connection::open(&projekt)
        .unwrap()
        .pragma_update(None, "user_version", 99)
        .unwrap();
    let vorher = datei_stand(&projekt);
    let ziel = dir.path().join("haeuser.json");
    let ex = hg(&["export", projekt.to_str().unwrap(), ziel.to_str().unwrap()]);
    assert!(!ex.status.success());
    assert!(
        text(&ex.stderr).contains("Die Datei stammt aus einer neueren Version"),
        "{}",
        text(&ex.stderr)
    );
    assert!(!ziel.exists());
    assert!(datei_stand(&projekt) == vorher,);
}

#[test]
fn zweiter_import_bricht_ab() {
    let dir = tempfile::tempdir().unwrap();
    let projekt = dir.path().join("z.hausgeschichte");
    assert!(hg(&["neu", projekt.to_str().unwrap()]).status.success());
    let dateien = ods_dateien();
    assert!(importieren(&projekt, &dateien[..1]).status.success());
    let vorher = std::fs::read(&projekt).unwrap();
    let zweiter = importieren(&projekt, &dateien[..1]);
    assert_eq!(zweiter.status.code(), Some(1));
    assert!(
        text(&zweiter.stderr).contains("schon Daten"),
        "{}",
        text(&zweiter.stderr)
    );
    assert_eq!(std::fs::read(&projekt).unwrap(), vorher);
}

#[test]
fn neu_auf_vorhandene_datei() {
    let dir = tempfile::tempdir().unwrap();
    let projekt = dir.path().join("z.hausgeschichte");
    std::fs::write(&projekt, b"wichtig").unwrap();
    let r = hg(&["neu", projekt.to_str().unwrap()]);
    assert_eq!(r.status.code(), Some(1));
    assert_eq!(std::fs::read(&projekt).unwrap(), b"wichtig");
}

#[test]
fn unbekannte_ods() {
    let dir = tempfile::tempdir().unwrap();
    let projekt = dir.path().join("z.hausgeschichte");
    assert!(hg(&["neu", projekt.to_str().unwrap()]).status.success());
    let fremd = dir.path().join("foo.ods");
    std::fs::write(&fremd, b"x").unwrap();
    let r = importieren(&projekt, &[fremd.to_string_lossy().into_owned()]);
    assert_eq!(r.status.code(), Some(1));
    assert!(text(&r.stderr).contains("foo.ods"), "{}", text(&r.stderr));
    let leer = hg(&["pruefen", projekt.to_str().unwrap()]);
    assert!(text(&leer.stdout).contains("0 Fundstellen zu prüfen"));
}

#[test]
fn doppeltes_buch() {
    let dir = tempfile::tempdir().unwrap();
    let projekt = dir.path().join("z.hausgeschichte");
    assert!(hg(&["neu", projekt.to_str().unwrap()]).status.success());
    let b4 = ods_dateien()
        .into_iter()
        .find(|d| d.contains("BVII 4"))
        .unwrap();
    let kopie = dir.path().join("Kopie BVII 4.ods");
    std::fs::copy(&b4, &kopie).unwrap();
    let r = importieren(
        &projekt,
        &[b4.clone(), kopie.to_string_lossy().into_owned()],
    );
    assert_eq!(r.status.code(), Some(1));
    let fehler = text(&r.stderr);
    assert!(
        fehler.contains("Brandkataster BVII 4 1817 bis 1871.ods")
            && fehler.contains("Kopie BVII 4.ods"),
        "{fehler}"
    );
}

#[test]
fn projekt_fehlt() {
    let r = hg(&["pruefen", "/gibt/es/nicht.hausgeschichte"]);
    assert_eq!(r.status.code(), Some(1));
    assert!(text(&r.stderr).contains("gibt es nicht"));
}

#[test]
fn tabelle_importieren() {
    let dir = tempfile::tempdir().unwrap();
    let projekt = dir.path().join("z.hausgeschichte");
    let p = projekt.to_str().unwrap();
    assert!(hg(&["neu", p]).status.success());
    let register = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../beispiel/Bürgerbuch Verzeichnis 1875 bis 1885.ods");
    let aus = hg(&[
        "import",
        "tabelle",
        p,
        register.to_str().unwrap(),
        "--titel",
        "Bürgerbuch (Verzeichnis)",
        "--signatur",
        "B III 1",
        "--von",
        "1875",
        "--bis",
        "1885",
        "--rolle",
        "Bürger",
    ]);
    assert!(aus.status.success(), "{}", text(&aus.stderr));
    let o = text(&aus.stdout);
    assert!(
        o.contains("Spalten: A Hausnummer, B Nachname Vorname"),
        "{o}"
    );
    assert!(o.contains("Fundstellen"), "{o}");

    let kurz = hg(&["import", "tabelle", p, register.to_str().unwrap()]);
    assert!(!kurz.status.success(), "ohne Titel abgelehnt");
    assert!(
        text(&kurz.stderr).contains("--titel"),
        "{}",
        text(&kurz.stderr)
    );
}

#[test]
fn zaehlungen_und_zuordnung() {
    let dir = tempfile::tempdir().unwrap();
    let projekt = dir.path().join("z.hausgeschichte");
    let p = projekt.to_str().unwrap();
    assert!(hg(&["neu", p]).status.success());
    let mut args = vec!["import", "brandkataster", p];
    let ods = ods_dateien();
    args.extend(ods.iter().map(String::as_str));
    assert!(hg(&args).status.success());
    let alt = hg(&[
        "zaehlung",
        p,
        "Zählung 1796",
        "--von",
        "1796",
        "--bis",
        "1817",
        "--quelle",
        "B VII 1",
        "--quelle",
        "B VII 2",
        "--quelle",
        "B VII 3",
    ]);
    assert!(alt.status.success(), "{}", text(&alt.stderr));
    let neu = hg(&[
        "zaehlung",
        p,
        "Zählung 1817",
        "--von",
        "1817",
        "--quelle",
        "B VII 4",
        "--quelle",
        "B VII 5",
    ]);
    assert!(neu.status.success(), "{}", text(&neu.stderr));
    let liste = text(&hg(&["zaehlung", p]).stdout);
    assert!(
        liste.contains("Zählung 1796 (1796–1817): 3 Quellen"),
        "{liste}"
    );
    assert!(
        liste.contains("Zählung 1817 (ab 1817): 2 Quellen"),
        "{liste}"
    );
    assert!(
        !liste.contains("Hausnummern"),
        "leere Standardzählung verschwindet: {liste}"
    );

    // quelle_verschieben trennt die Personen schon; nichts zu reparieren
    let r = hg(&["reparieren", p]);
    assert!(r.status.success(), "{}", text(&r.stderr));
    assert!(
        text(&r.stdout).contains("0 Personen getrennt"),
        "{}",
        text(&r.stdout)
    );

    let z = hg(&["zuordnen", p, "Zählung 1796", "Zählung 1817"]);
    assert!(z.status.success(), "{}", text(&z.stderr));
    let o = text(&z.stdout);
    assert!(o.contains("Vorschläge gespeichert"), "{o}");
    // Rathaus 124 ½ → 125 ist ein Vorschlag
    assert!(o.contains("124 ½ → 125"), "{o}");

    let unbekannt = hg(&["zaehlung", p, "X", "--quelle", "B VII 9"]);
    assert!(!unbekannt.status.success());
    assert!(text(&unbekannt.stderr).contains("B VII 9"));
}

#[test]
fn folge_eines_hauses() {
    let dir = tempfile::tempdir().unwrap();
    let projekt = dir.path().join("z.hausgeschichte");
    let p = projekt.to_str().unwrap();
    assert!(hg(&["neu", p]).status.success());
    assert!(importieren(&projekt, &ods_dateien()).status.success());
    let f = hg(&["folge", p, "102"]);
    assert!(f.status.success(), "{}", text(&f.stderr));
    let o = text(&f.stdout);
    assert!(o.contains("Georg Falkner"), "{o}");
    assert!(o.contains("B VII 4"), "{o}");
    assert!(o.contains("Stufen"), "{o}");

    let z = hg(&["folge", p, "102", "--zaehlung", "Gibt es nicht"]);
    assert!(!z.status.success());
    assert!(text(&z.stderr).contains("Gibt es nicht"));
    let h = hg(&["folge", p, "999"]);
    assert!(!h.status.success());
    assert!(text(&h.stderr).contains("999"));
}

#[test]
fn personen_ueber_haeuser() {
    let dir = tempfile::tempdir().unwrap();
    let projekt = dir.path().join("z.hausgeschichte");
    let p = projekt.to_str().unwrap();
    assert!(hg(&["neu", p]).status.success());
    assert!(importieren(&projekt, &ods_dateien()).status.success());
    for (name, von, quellen) in [
        (
            "Zählung 1796",
            "1796",
            &["B VII 1", "B VII 2", "B VII 3"][..],
        ),
        ("Zählung 1817", "1817", &["B VII 4", "B VII 5"][..]),
    ] {
        let mut args = vec!["zaehlung", p, name, "--von", von];
        for q in quellen {
            args.extend(["--quelle", q]);
        }
        assert!(hg(&args).status.success());
    }
    assert!(
        hg(&["zuordnen", p, "Zählung 1796", "Zählung 1817"])
            .status
            .success()
    );

    let k = hg(&["personen", p, "--limit", "3"]);
    assert!(k.status.success(), "{}", text(&k.stderr));
    let o = text(&k.stdout);
    assert!(o.starts_with("[gleiches Haus, andere Zählung]"), "{o}");
    assert!(
        o.contains("(Zählung 1796)") && o.contains("(Zählung 1817)"),
        "{o}"
    );
    assert!(o.contains("Gruppen, davon 3 gezeigt"), "{o}");
    assert!(o.contains("Umzug?: "), "Bilanz je Einschätzung: {o}");
    assert_eq!(o.matches("\n[").count() + 1, 3, "drei Gruppen: {o}");

    // die erste Person der ersten Gruppe ansehen
    let id = o
        .split('#')
        .nth(1)
        .and_then(|r| r.split_whitespace().next())
        .unwrap()
        .to_string();
    let a = hg(&["person", p, &id]);
    assert!(a.status.success(), "{}", text(&a.stderr));
    let o = text(&a.stdout);
    assert!(o.contains(&format!("(#{id})")), "{o}");
    assert!(o.contains("Nr. "), "{o}");
    assert!(o.contains("B VII "), "{o}");

    let fehlt = hg(&["person", p, "999999"]);
    assert!(!fehlt.status.success());
    assert!(text(&fehlt.stderr).contains("999999"));
}

#[test]
fn karte_importieren_und_auflisten() {
    let dir = tempfile::tempdir().unwrap();
    let projekt = dir.path().join("z.hausgeschichte");
    let p = projekt.to_str().unwrap();
    assert!(hg(&["neu", p]).status.success());
    assert!(importieren(&projekt, &ods_dateien()).status.success());
    let z = hg(&[
        "zaehlung",
        p,
        "Zählung 1817",
        "--von",
        "1817",
        "--quelle",
        "B VII 4",
        "--quelle",
        "B VII 5",
    ]);
    assert!(z.status.success(), "{}", text(&z.stderr));
    let svg =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../beispiel/Hausnummernplan 1833.svg");
    let svg = svg.to_str().unwrap();

    let falsch = hg(&["karte", p, svg, "--name", "Plan", "--zaehlung", "1900"]);
    assert!(!falsch.status.success());
    assert!(
        text(&falsch.stderr).contains("Keine Zählung"),
        "{}",
        text(&falsch.stderr)
    );

    let k = hg(&[
        "karte",
        p,
        svg,
        "--name",
        "Hausnummernplan 1833",
        "--zaehlung",
        "Zählung 1817",
        "--jahr",
        "1833",
    ]);
    assert!(k.status.success(), "{}", text(&k.stderr));
    let aus = text(&k.stdout);
    assert!(aus.contains("164 Hausnummern erkannt"), "{aus}");
    assert!(aus.contains("Passt: "), "{aus}");
    assert!(aus.contains("Nur im Plan ("), "{aus}");
    assert!(aus.contains("Nur im Projekt ("), "{aus}");
    assert!(aus.contains("Unklar: 108 a-b"), "{aus}");

    let liste = hg(&["karten", p]);
    assert!(liste.status.success(), "{}", text(&liste.stderr));
    let liste = text(&liste.stdout);
    assert!(
        liste.contains("Hausnummernplan 1833 (1833, Zählung 1817)"),
        "{liste}"
    );
}

#[test]
fn export_mit_zaehlungen_zuordnungen_und_plan() {
    let dir = tempfile::tempdir().unwrap();
    let projekt = dir.path().join("z.hausgeschichte");
    let ziel = dir.path().join("haeuser.json");
    let p = projekt.to_str().unwrap();
    assert!(hg(&["neu", p]).status.success());
    assert!(importieren(&projekt, &ods_dateien()).status.success());
    for args in [
        vec![
            "zaehlung",
            p,
            "Zählung 1796",
            "--von",
            "1796",
            "--bis",
            "1817",
            "--quelle",
            "B VII 1",
            "--quelle",
            "B VII 2",
            "--quelle",
            "B VII 3",
        ],
        vec![
            "zaehlung",
            p,
            "Zählung 1817",
            "--von",
            "1817",
            "--quelle",
            "B VII 4",
            "--quelle",
            "B VII 5",
        ],
        vec!["zuordnen", p, "Zählung 1796", "Zählung 1817"],
    ] {
        let o = hg(&args);
        assert!(o.status.success(), "{}", text(&o.stderr));
    }
    let svg =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../beispiel/Hausnummernplan 1833.svg");
    let k = hg(&[
        "karte",
        p,
        svg.to_str().unwrap(),
        "--name",
        "Hausnummernplan 1833",
        "--zaehlung",
        "Zählung 1817",
        "--jahr",
        "1833",
    ]);
    assert!(k.status.success(), "{}", text(&k.stderr));

    let ex = hg(&["export", p, ziel.to_str().unwrap()]);
    assert!(ex.status.success(), "{}", text(&ex.stderr));
    let roh = std::fs::read_to_string(&ziel).unwrap();
    assert!(!roh.contains("<svg"), "keine SVG im Export");
    let json: serde_json::Value = serde_json::from_str(&roh).unwrap();
    assert_eq!(json["format"], "hausgeschichte/1");
    let namen: Vec<&str> = json["zaehlungen"]
        .as_array()
        .unwrap()
        .iter()
        .map(|z| z["name"].as_str().unwrap())
        .collect();
    assert_eq!(namen, ["Zählung 1796", "Zählung 1817"]);
    let haeuser = json["haeuser"].as_array().unwrap();
    assert!(
        haeuser
            .iter()
            .any(|h| h["zaehlung"] == "Zählung 1817" && h["nr"] == "125")
    );
    // Rathaus 124 ½ → 125 ist ein Vorschlag
    assert!(json["zuordnungen"].as_array().unwrap().iter().any(|z| {
        z["alt"]["nr"] == "124 ½" && z["neu"]["nr"] == "125" && z["status"] == "vorschlag"
    }));
    // jede Nennung verweist auf eine Person der Liste
    let personen: std::collections::HashSet<&str> = json["personen"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    for h in haeuser {
        for f in h["fundstellen"].as_array().unwrap() {
            assert!(f["pruefgrund"].is_array());
            for n in f["personen"].as_array().unwrap() {
                assert!(personen.contains(n["person_id"].as_str().unwrap()), "{n}");
            }
        }
    }
    let h102 = haeuser
        .iter()
        .find(|h| h["zaehlung"] == "Zählung 1817" && h["nr"] == "102")
        .unwrap();
    assert!(!h102["besitzerfolge"].as_array().unwrap().is_empty());
    let plan = &json["plaene"][0];
    assert_eq!(plan["name"], "Hausnummernplan 1833");
    let flaechen = plan["flaechen"].as_array().unwrap();
    assert!(flaechen.iter().any(|f| f["nr"] == "125"), "Fläche mit Haus");
    assert!(!plan["beschriftungen"].as_array().unwrap().is_empty());
}

#[test]
fn karte_aus_einem_bild() {
    let dir = tempfile::tempdir().unwrap();
    let projekt = dir.path().join("z.hausgeschichte");
    let p = projekt.to_str().unwrap();
    assert!(hg(&["neu", p]).status.success());
    // kleinstes gültiges PNG: 1 × 1 Pixel
    let png: &[u8] =
        b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\
\0\0\0\rIDATx\x9cc\0\x01\0\0\x05\0\x01\r\n-\xb4\0\0\0\0IEND\xaeB`\x82";
    let scan = dir.path().join("Scan.PNG");
    std::fs::write(&scan, png).unwrap();
    let ein = hg(&[
        "karte",
        p,
        scan.to_str().unwrap(),
        "--name",
        "Uraufnahme",
        "--zaehlung",
        "Hausnummern",
    ]);
    assert!(ein.status.success(), "{}", text(&ein.stderr));
    let liste = hg(&["karten", p]);
    assert!(text(&liste.stdout).contains("Uraufnahme"));
}

#[test]
fn schreibender_befehl_meldet_umstellung_einmal() {
    let dir = tempfile::tempdir().unwrap();
    let projekt = dir.path().join("alt.hausgeschichte");
    datei_mit_schema_3(&projekt);
    let p = projekt.to_str().unwrap();
    let meldung = "Der vorherige Stand liegt daneben als alt.vor-schema-11.hausgeschichte.";
    let lesen = hg(&["personen", p]);
    assert!(!text(&lesen.stderr).contains("umgestellt"));
    let erstes = hg(&["reparieren", p]);
    assert!(erstes.status.success(), "{}", text(&erstes.stderr));
    assert!(
        text(&erstes.stderr).contains(meldung),
        "{}",
        text(&erstes.stderr)
    );
    assert!(
        !text(&erstes.stdout).contains("umgestellt"),
        "nur auf stderr"
    );
    assert!(dir.path().join("alt.vor-schema-11.hausgeschichte").exists());
    let zweites = hg(&["reparieren", p]);
    assert!(!text(&zweites.stderr).contains("umgestellt"));
}
