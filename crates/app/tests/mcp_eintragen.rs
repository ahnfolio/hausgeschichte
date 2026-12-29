//! `Hausgeschichte --mcp`: Eine KI trägt ein und schlägt vor.

mod gemeinsam;

use hausgeschichte_app::app::{App, Message};
use hausgeschichte_app::freigabe;
use hausgeschichte_app::mcp::{Quellen, antwort};
use serde_json::{Value, json};

struct Dorf {
    dir: tempfile::TempDir,
    app: App,
    q: Quellen,
}

fn dorf(frei: bool) -> Dorf {
    let (dir, app) = gemeinsam::haselbronn();
    let zuletzt = dir.path().join("zuletzt.json");
    if frei {
        freigabe::setzen(Some(&zuletzt), &app.projekt().unwrap().pfad, true).unwrap();
    }
    let q = Quellen {
        zuletzt: Some(zuletzt),
        ..Default::default()
    };
    let m = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {"clientInfo": {"name": "claude-ai", "title": "Claude Desktop"}}});
    antwort(&q, m.to_string().as_bytes()).unwrap();
    Dorf { dir, app, q }
}

fn rufen(q: &Quellen, name: &str, mut a: Value) -> Result<Value, String> {
    if a.get("projekt").is_none() {
        a["projekt"] = json!("haselbronn");
    }
    let m = json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call",
        "params": {"name": name, "arguments": a}});
    let r = antwort(q, m.to_string().as_bytes()).unwrap();
    let text = r["result"]["content"][0]["text"].as_str().unwrap();
    if r["result"]["isError"] == true {
        Err(text.to_owned())
    } else {
        Ok(serde_json::from_str(text).unwrap())
    }
}

fn beginnen(d: &Dorf) -> i64 {
    rufen(
        &d.q,
        "durchgang_beginnen",
        json!({"beschreibung": "Bürgerbuch, S. 12"}),
    )
    .unwrap()["durchgang"]
        .as_i64()
        .unwrap()
}

#[test]
fn ohne_freigabe_schreibt_kein_werkzeug() {
    let d = dorf(false);
    let pfad = d.app.projekt().unwrap().pfad.clone();
    let vorher = std::fs::read(&pfad).unwrap();
    let alle = [
        "durchgang_beginnen",
        "quelle_eintragen",
        "fundstellen_eintragen",
        "eintrag_berichtigen",
        "vorschlagen",
        "aendern",
        "aenderung_zuruecknehmen",
    ];
    for name in alle {
        let f = rufen(&d.q, name, json!({})).unwrap_err();
        assert!(f.contains("Prüfen › Von KI"), "{name}: {f}");
    }
    let u = rufen(&d.q, "projekt_uebersicht", json!({})).unwrap();
    assert_eq!(u["ki_darf_eintragen"], false);
    assert_eq!(std::fs::read(&pfad).unwrap(), vorher);

    // Die Erlaubnis gilt der Datei an ihrem Ort, nicht ihrer Kopie
    let zuletzt = d.dir.path().join("zuletzt.json");
    freigabe::setzen(Some(&zuletzt), &pfad, true).unwrap();
    assert!(freigabe::erlaubt(Some(&zuletzt), &pfad));
    let kopie = d.dir.path().join("kopie.hausgeschichte");
    std::fs::copy(&pfad, &kopie).unwrap();
    hausgeschichte_app::zuletzt::merken(&zuletzt, &kopie);
    for name in alle {
        rufen(&d.q, name, json!({"projekt": "kopie"})).unwrap_err();
    }
    assert_eq!(std::fs::read(&kopie).unwrap(), vorher);
    // und lässt sich jederzeit zurücknehmen
    beginnen(&d);
    freigabe::setzen(Some(&zuletzt), &pfad, false).unwrap();
    rufen(&d.q, "durchgang_beginnen", json!({"beschreibung": "x"})).unwrap_err();
}

#[test]
fn vom_auftrag_bis_in_die_offene_app() {
    let mut d = dorf(true);
    let nr = beginnen(&d);
    let q = rufen(
        &d.q,
        "quelle_eintragen",
        json!({"durchgang": nr, "titel": "Bürgerbuch", "von": 1820, "bis": 1830}),
    )
    .unwrap()["quelle"]
        .clone();
    let e = rufen(
        &d.q,
        "fundstellen_eintragen",
        json!({"durchgang": nr, "quelle": q, "fundstellen": [
            {"angabe": "S. 12", "haus": 102, "wortlaut": "Eva Neu, Wittib, u. Hans Neu",
             "personen": [
                {"rolle": "Besitzer", "vorname": "Eva", "nachname": "Neu", "zusatz": "Witwe", "jahr": 1822},
                {"rolle": "Besitzer", "vorname": "Hans", "nachname": "Neu", "folge": "gemeinsam"}],
             "gebaeude": [{"art": "Wohnhaus", "wert": 100}],
             "unsicher": ["Hans oder Hanns"]},
            {"angabe": "S. 13", "wortlaut": "leer"},
        ]}),
    )
    .unwrap();
    assert_eq!(e["eingetragen"], 2);
    let id = e["fundstellen"][0]["fundstelle"].clone();
    let f = rufen(&d.q, "fundstelle_lesen", json!({"fundstelle": id})).unwrap();
    assert_eq!(f["von_ki"], true);
    assert_eq!(f["zu_pruefen"], true);
    assert_eq!(f["nennungen"][1]["folge"], "gemeinsam");
    assert_eq!(f["gebaeude"][0]["gulden"], 100);
    let h = rufen(&d.q, "haus_lesen", json!({"nummer": "102"})).unwrap();
    assert!(h.to_string().contains("\"von_ki_ungeprueft\":true"));

    // die offene App übernimmt es und nennt das Programm
    let _ = d.app.update(Message::FremdPruefen);
    let p = d.app.projekt().unwrap();
    assert!(
        p.quellen
            .iter()
            .any(|q| q.titel == "Bürgerbuch" && q.von_ki)
    );
    let du = p.projekt.durchgang(nr).unwrap().unwrap();
    assert_eq!(
        (du.programm.as_str(), du.fundstellen),
        ("Claude Desktop", 2)
    );

    rufen(
        &d.q,
        "eintrag_berichtigen",
        json!({"durchgang": nr, "fundstelle": id, "neu": {"angabe": "S. 12a", "wortlaut": "Eva Neu"}}),
    )
    .unwrap();
    let f = rufen(&d.q, "fundstelle_lesen", json!({"fundstelle": id})).unwrap();
    assert_eq!(f["angabe"], "S. 12a");
    let l = rufen(&d.q, "durchgang_lesen", json!({"durchgang": nr})).unwrap();
    assert_eq!(l["offene_fundstellen"].as_array().unwrap().len(), 2);
}

#[test]
fn verschriebenes_wird_abgelehnt_statt_verschluckt() {
    let d = dorf(true);
    let nr = beginnen(&d);
    let q = d.app.projekt().unwrap().quellen[0].id;
    let versuch = |f: Value| {
        rufen(
            &d.q,
            "fundstellen_eintragen",
            json!({"durchgang": nr, "quelle": q, "fundstellen": [
                {"angabe": "S. 1", "wortlaut": "x"}, f]}),
        )
        .unwrap_err()
    };
    let f = versuch(json!({"angabe": "S. 2", "wortlaut": "x", "hausnummer": "5"}));
    assert!(
        f.contains("Fundstelle 2 von 2") && f.contains("hausnummer"),
        "{f}"
    );
    for falsch in [
        json!({"angabe": "S. 2"}),
        json!({"angabe": "S. 2", "wortlaut": "x", "personen": [{"vorname": "Eva"}]}),
        json!({"angabe": "S. 2", "wortlaut": "x", "personen": [{"nachname": "Neu", "jahr": 18220}]}),
        json!({"angabe": "S. 2", "wortlaut": "x", "personen": "Eva"}),
        json!("S. 2"),
    ] {
        versuch(falsch);
    }
    let l = rufen(&d.q, "durchgang_lesen", json!({"durchgang": nr})).unwrap();
    assert_eq!(l["fundstellen"], 0);
}

#[test]
fn vorschlagen_aendert_noch_nichts() {
    let d = dorf(true);
    let nr = beginnen(&d);
    let p = d.app.projekt().unwrap();
    let fs = p.fundstellen[0].id;
    let v = |a: Value| rufen(&d.q, "vorschlagen", a);
    let vorher = p.projekt.erfassung_von(fs).unwrap().unwrap();
    v(
        json!({"durchgang": nr, "art": "fundstelle_aendern", "fundstelle": fs,
        "begruendung": "steht so da", "neu": {"bemerkung": "am Rand: verkauft"}}),
    )
    .unwrap();
    assert_eq!(p.projekt.erfassung_von(fs).unwrap().unwrap(), vorher);
    let l = p.projekt.vorschlaege().unwrap();
    assert_eq!(l[0].zeilen.len(), 1, "nur die Bemerkung: {:?}", l[0].zeilen);

    let quelle = &p.quellen[0];
    v(
        json!({"durchgang": nr, "art": "quelle_aendern", "quelle": quelle.id,
        "begruendung": "Titelblatt", "neu": {"archiv": "Staatsarchiv"}}),
    )
    .unwrap();
    let l = p.projekt.vorschlaege().unwrap();
    assert_eq!(l[1].zeilen.len(), 1, "{:?}", l[1].zeilen);
    let personen = p.projekt.personen_suchen("a").unwrap();
    v(json!({"durchgang": nr, "art": "zusammenfuehren",
        "personen": [personen[0].id, personen[1].id], "begruendung": "Umzug"}))
    .unwrap();
    v(json!({"durchgang": nr, "art": "fundstelle_loeschen", "fundstelle": fs, "begruendung": "doppelt"}))
        .unwrap();
    for falsch in [
        json!({"durchgang": nr, "art": "zusammenfuehren", "personen": [1], "begruendung": "x"}),
        json!({"durchgang": nr, "art": "fundstelle_loeschen", "fundstelle": fs}),
        json!({"durchgang": nr, "art": "zuordnung_bestaetigen", "zuordnung": 9999, "begruendung": "x"}),
        json!({"durchgang": nr, "art": "person_loeschen", "begruendung": "x"}),
        json!({"durchgang": nr, "art": "fundstelle_aendern", "fundstelle": fs,
            "begruendung": "x", "neu": {"titel": "y"}}),
    ] {
        v(falsch).unwrap_err();
    }
}

#[test]
fn unbekannte_angaben_werden_gemeldet() {
    let d = dorf(true);
    let nr = beginnen(&d);
    let f = rufen(
        &d.q,
        "quelle_eintragen",
        json!({"durchgang": nr, "titel": "Bürgerbuch", "art": "Bürgerbuch"}),
    )
    .unwrap_err();
    assert!(f.contains("„art“") && f.contains("art_der_quelle"), "{f}");
    let l = rufen(&d.q, "durchgang_lesen", json!({"durchgang": nr})).unwrap();
    assert_eq!(l["quellen"], 0);
}

#[test]
fn ein_name_wechselt_nicht_still_die_datei() {
    let d = dorf(true);
    let nr = beginnen(&d);
    let pfad = d.app.projekt().unwrap().pfad.clone();
    let zuletzt = d.q.zuletzt.clone().unwrap();
    // dieselbe Datei an einem anderen Ort, mit demselben Durchgang und auch freigegeben
    let kopie = d.dir.path().join("Kopie").join("haselbronn.hausgeschichte");
    std::fs::create_dir(kopie.parent().unwrap()).unwrap();
    std::fs::copy(&pfad, &kopie).unwrap();
    freigabe::setzen(Some(&zuletzt), &kopie, true).unwrap();
    let quelle = json!({"durchgang": nr, "titel": "Bürgerbuch"});
    // beide bekannt: Der bloße Name genügt nicht mehr
    hausgeschichte_app::zuletzt::merken(&zuletzt, &kopie);
    rufen(&d.q, "quelle_eintragen", quelle.clone()).unwrap_err();
    // nur noch die andere bekannt: Der Name meint jetzt eine andere Datei
    hausgeschichte_app::zuletzt::vergessen(&zuletzt, &pfad);
    let f = rufen(&d.q, "quelle_eintragen", quelle.clone()).unwrap_err();
    assert!(f.contains("anderes Projekt"), "{f}");
    let l = antwort(
        &d.q,
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": "projekte_auflisten", "arguments": {}}})
        .to_string()
        .as_bytes(),
    );
    assert!(l.is_some());
    rufen(&d.q, "quelle_eintragen", quelle).unwrap();
}

#[cfg(unix)]
#[test]
fn ausschalten_gilt_auch_ueber_einen_verweis() {
    let d = dorf(true);
    let pfad = d.app.projekt().unwrap().pfad.clone();
    let zuletzt = d.q.zuletzt.clone().unwrap();
    let verweis = d.dir.path().join("verweis.hausgeschichte");
    std::os::unix::fs::symlink(&pfad, &verweis).unwrap();
    assert!(freigabe::erlaubt(Some(&zuletzt), &verweis));
    freigabe::setzen(Some(&zuletzt), &verweis, false).unwrap();
    assert!(!freigabe::erlaubt(Some(&zuletzt), &pfad));
}

#[test]
fn ungeprueftes_steht_bei_person_und_wert_dabei() {
    let d = dorf(true);
    let nr = beginnen(&d);
    let q = d.app.projekt().unwrap().quellen[0].id;
    let e = rufen(
        &d.q,
        "fundstellen_eintragen",
        json!({"durchgang": nr, "quelle": q, "fundstellen": [
            {"angabe": "S. 12", "haus": "102", "wortlaut": "Eva Neu, Backhaus 50 fl.",
             "personen": [{"vorname": "Eva", "nachname": "Neu"}],
             "gebaeude": [{"art": "Backhaus", "wert": "50 fl."}]}]}),
    )
    .unwrap();
    let person = &e["fundstellen"][0]["personen"][0]["person"];
    let p = rufen(&d.q, "person_lesen", json!({"person": person})).unwrap();
    assert_eq!(
        p["haeuser"][0]["nennungen"][0]["von_ki_ungeprueft"], true,
        "{p}"
    );
    let h = rufen(&d.q, "haus_lesen", json!({"nummer": "102"})).unwrap();
    let g = h["gebaeude"].to_string();
    assert!(g.contains("\"von_ki_ungeprueft\":true"), "{g}");
}

#[test]
fn personen_entscheidet_der_nutzer() {
    let mut d = dorf(true);
    let nr = beginnen(&d);
    let l = rufen(&d.q, "personen_vergleichen", json!({})).unwrap();
    let paar = |i: usize| l["faelle"][i]["hinweise"][0]["personen"].clone();
    let (a, b) = (paar(0), paar(1));
    rufen(
        &d.q,
        "vorschlagen",
        json!({"durchgang": nr, "art": "verschieden", "personen": a, "begruendung": "x"}),
    )
    .unwrap();
    rufen(
        &d.q,
        "vorschlagen",
        json!({"durchgang": nr, "art": "vater_sohn", "vater": b[0], "sohn": b[1], "begruendung": "x"}),
    )
    .unwrap();
    rufen(
        &d.q,
        "vorschlagen",
        json!({"durchgang": nr, "art": "vater_sohn", "vater": b[0], "begruendung": "x"}),
    )
    .unwrap_err();
    let verschiedene =
        |q: &Quellen| rufen(q, "personen_vergleichen", json!({"liste": "verschieden"})).unwrap();
    assert_eq!(verschiedene(&d.q)["insgesamt"], 0, "nur vorgeschlagen");
    let _ = d.app.update(Message::FremdPruefen);
    let offen = d.app.projekt().unwrap().projekt.vorschlaege().unwrap();
    for v in offen {
        let _ = d.app.update(Message::VorschlagAnnehmen(v.id));
    }
    assert_eq!(verschiedene(&d.q)["insgesamt"], 2);
    let g = rufen(&d.q, "personen_vergleichen", json!({"personen": b})).unwrap();
    assert_eq!(g["nicht_dieselbe_person"][0]["grund"], "Vater und Sohn");
}

#[test]
fn aendern_gilt_sofort_und_laesst_sich_zuruecknehmen() {
    let mut d = dorf(true);
    let nr = beginnen(&d);
    let l = rufen(&d.q, "personen_vergleichen", json!({})).unwrap();
    let paar = l["faelle"][0]["hinweise"][0]["personen"].clone();
    let verschiedene = |q: &Quellen| {
        rufen(q, "personen_vergleichen", json!({"liste": "verschieden"})).unwrap()["insgesamt"]
            .clone()
    };
    let a = json!({"durchgang": nr, "art": "verschieden", "personen": paar, "begruendung": "zwei Höfe"});
    let r = rufen(&d.q, "aendern", a.clone()).unwrap();
    assert_eq!(r["geaendert"], true);
    assert_eq!(verschiedene(&d.q), 1, "gilt sofort");
    let g = rufen(&d.q, "durchgang_lesen", json!({"durchgang": nr})).unwrap();
    assert_eq!(g["ungepruefte_aenderungen"][0]["begruendung"], "zwei Höfe");
    assert_eq!(g["davon_aenderungen_ungeprueft"], 1);

    // die KI nimmt ihre eigene zurück und darf es danach noch einmal
    let weg = json!({"durchgang": nr, "aenderung": r["aenderung"]});
    rufen(&d.q, "aenderung_zuruecknehmen", weg.clone()).unwrap();
    assert_eq!(verschiedene(&d.q), 0);
    rufen(&d.q, "aenderung_zuruecknehmen", weg).unwrap_err();
    let r = rufen(&d.q, "aendern", a).unwrap();
    assert_eq!(r["geaendert"], true);

    // was ein Mensch eingetragen hat, bleibt: nur ein Vorschlag
    let fs = d
        .app
        .projekt()
        .unwrap()
        .fundstellen
        .iter()
        .find(|f| !f.pruefen)
        .unwrap()
        .id;
    let r = rufen(
        &d.q,
        "aendern",
        json!({"durchgang": nr, "art": "fundstelle_loeschen", "fundstelle": fs, "begruendung": "doppelt"}),
    )
    .unwrap();
    assert_eq!(r["geaendert"], false);
    assert!(r["vorschlag"].is_i64() && r["warum"].is_string());

    // in der App steht es zum Prüfen da
    let _ = d.app.update(Message::FremdPruefen);
    let p = d.app.projekt().unwrap();
    assert_eq!((p.ki_aenderungen.len(), p.vorschlaege.len()), (1, 1));
    assert_eq!(hausgeschichte_app::ki::offen(p), 2);
}
