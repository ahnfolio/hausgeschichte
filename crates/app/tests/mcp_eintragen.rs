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
        "durchgang_zuruecknehmen",
        "lesepult_einlesen",
        "tabelle_importieren",
        "karte_importieren",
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

#[test]
fn karte_lesen_und_vorschlagen() {
    use kern::karte::NeuerPlan;
    use kern::{NeueZeichnung, ZeichnungAngaben, ZeichnungArt};
    let d = dorf(true);
    let pfad = d.app.projekt().unwrap().pfad.clone();
    let leer = rufen(&d.q, "karten_auflisten", json!({})).unwrap();
    assert_eq!(leer["karten"], json!([]));
    assert!(rufen(&d.q, "karte_lesen", json!({})).is_err());

    let mut p = kern::Projekt::oeffnen(&pfad).unwrap();
    let zaehlung = p.zaehlungen().unwrap()[0].id;
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 50">
      <path d="M10 10 h10 v10 h-10 z" fill="#ff5555"/><text x="13" y="17" style="font-size:4px">55</text></svg>"##;
    let plan = p
        .plan_importieren_svg(
            &NeuerPlan {
                name: "Ortsplan".into(),
                zaehlung_id: zaehlung,
                jahr: Some(1833),
                ..Default::default()
            },
            svg,
        )
        .unwrap()
        .plan_id;
    let mut zeichne = |art, punkte: &[[f64; 2]], bis| {
        p.zeichnung_anlegen(
            plan,
            &NeueZeichnung {
                art,
                punkte: punkte.to_vec(),
                breiten: if art == ZeichnungArt::Strasse {
                    vec![4.0; punkte.len()]
                } else {
                    Vec::new()
                },
                angaben: ZeichnungAngaben {
                    bis,
                    ..Default::default()
                },
            },
        )
        .unwrap()
    };
    let grund = ZeichnungArt::Grundstueck;
    let a = zeichne(
        grund,
        &[[5.0, 5.0], [25.0, 5.0], [25.0, 25.0], [5.0, 25.0]],
        None,
    );
    let b = zeichne(
        grund,
        &[[25.0, 5.0], [45.0, 5.0], [45.0, 25.0], [25.0, 25.0]],
        Some(1861),
    );
    let s = zeichne(ZeichnungArt::Strasse, &[[0.0, 30.0], [90.0, 30.0]], None);
    drop(p);

    let k = &rufen(&d.q, "karten_auflisten", json!({})).unwrap()["karten"][0];
    assert_eq!(k["name"], "Ortsplan");
    assert_eq!(k["grundstuecke"], 2);
    let k = rufen(&d.q, "karte_lesen", json!({})).unwrap();
    assert_eq!(k["haeuser"], json!(["55"]));
    assert_eq!(k["grundstuecke"][0]["grenzt_an"], json!([b]));
    assert_eq!(k["strassen"][0]["zeichnung"], s);
    let k = rufen(&d.q, "karte_lesen", json!({"jahr": 1861})).unwrap();
    assert_eq!(k["insgesamt"], 1);

    let durchgang = beginnen(&d);
    let mut wunsch = json!({
        "durchgang": durchgang, "art": "karte_aendern", "zeichnung": a,
        "begruendung": "Urbar, S. 4: Hofraite zu Nr. 55, Flurnummer 112",
        "neu": {"name": "Fl.-Nr. 112", "haeuser": ["55"], "von": 1817},
    });
    // Auch „aendern“ gilt nicht sofort: Gezeichnet hat es ein Mensch
    let r = rufen(&d.q, "aendern", wunsch.clone()).unwrap();
    assert_eq!(r["geaendert"], false);
    let mut p = kern::Projekt::oeffnen(&pfad).unwrap();
    assert_eq!(p.zeichnung(a).unwrap().unwrap().name, None);
    let v = &p.vorschlaege().unwrap()[0];
    assert_eq!(v.titel, "Grundstück ohne Haus");
    assert_eq!(v.zeilen.len(), 3, "{:?}", v.zeilen);
    let id = v.id;
    p.vorschlag_annehmen(id).unwrap();
    let z = p.zeichnung(a).unwrap().unwrap();
    assert_eq!(z.name.as_deref(), Some("Fl.-Nr. 112"));
    assert_eq!((z.haeuser[0].1.as_str(), z.von), ("55", Some(1817)));
    drop(p);

    wunsch["neu"] = json!({"haeuser": ["9999"]});
    assert!(
        rufen(&d.q, "vorschlagen", wunsch.clone())
            .unwrap_err()
            .contains("9999")
    );
    wunsch["neu"] = json!({"von": null});
    rufen(&d.q, "vorschlagen", wunsch.clone()).unwrap();
    wunsch["neu"] = json!({"punkte": []});
    assert!(
        rufen(&d.q, "vorschlagen", wunsch).is_err(),
        "Formen ändert sie nicht"
    );
}

#[test]
fn namen_und_quellen_ordnen() {
    let mut d = dorf(true);
    let nr = beginnen(&d);
    let ruf = |d: &Dorf, art: &str, mut a: Value| {
        a["durchgang"] = json!(nr);
        a["art"] = json!(art);
        a["begruendung"] = json!("steht so da");
        rufen(&d.q, "aendern", a)
    };
    let g = rufen(&d.q, "schreibweisen", json!({"liste": "im_haus"})).unwrap();
    assert!(g["gruppen"][0]["personen"][1]["person"].is_i64(), "{g}");
    rufen(&d.q, "schreibweisen", json!({"liste": "x"})).unwrap_err();

    // Vor- und Nachname tauschen: genannt wird nur, was sich ändert
    let id = g["gruppen"][0]["personen"][0]["person"].clone();
    let name =
        |d: &Dorf| rufen(&d.q, "person_lesen", json!({"person": id})).unwrap()["name"].clone();
    let vorher = name(&d);
    let r = ruf(
        &d,
        "person_umbenennen",
        json!({"person": id, "neu": {"nachname": "Neumann"}}),
    )
    .unwrap();
    assert_eq!(r["geaendert"], true);
    assert!(name(&d).as_str().unwrap().ends_with(" Neumann"));
    ruf(
        &d,
        "person_umbenennen",
        json!({"person": id, "neu": {"nachnahme": "x"}}),
    )
    .unwrap_err();
    ruf(
        &d,
        "person_umbenennen",
        json!({"person": id, "neu": {"nachname": ""}}),
    )
    .unwrap_err();

    // ein Familienname in allen Häusern
    let l = rufen(&d.q, "schreibweisen", json!({"liste": "familiennamen"})).unwrap();
    let formen = |i: usize| l["familiennamen"][0]["formen"][i]["form"].clone();
    let r = ruf(
        &d,
        "familienname",
        json!({"formen": [formen(0), formen(1)], "neu": {"nachname": formen(0)}}),
    )
    .unwrap();
    assert_eq!(r["geaendert"], true);
    let danach = rufen(&d.q, "schreibweisen", json!({"liste": "familiennamen"})).unwrap();
    assert!(
        !danach
            .to_string()
            .contains(&format!("\"form\":{}", formen(1)))
    );

    // Quellen: Abschrift gilt gleich, die Zählung einer fremden Quelle ist ein Vorschlag
    let u = rufen(&d.q, "projekt_uebersicht", json!({})).unwrap();
    let quelle = |i: usize| u["quellen"][i]["quelle"].clone();
    ruf(&d, "abschrift", json!({"quelle": quelle(1), "neu": {}})).unwrap_err();
    let r = ruf(
        &d,
        "abschrift",
        json!({"quelle": quelle(1), "neu": {"abschrift_von": quelle(0)}}),
    )
    .unwrap();
    assert_eq!(r["geaendert"], true);
    ruf(
        &d,
        "quelle_zaehlung",
        json!({"quelle": quelle(4), "neu": {"zaehlung": "gibt es nicht"}}),
    )
    .unwrap_err();

    // die App zeigt alles, und der ganze Durchgang geht zurück
    let _ = d.app.update(Message::FremdPruefen);
    assert_eq!(d.app.projekt().unwrap().ki_aenderungen.len(), 3);
    let r = rufen(&d.q, "durchgang_zuruecknehmen", json!({"durchgang": nr})).unwrap();
    assert_eq!(r["aenderungen_zurueckgenommen"], 3, "{r}");
    assert_eq!(name(&d), vorher);
    rufen(&d.q, "durchgang_zuruecknehmen", json!({"durchgang": nr})).unwrap_err();

    // den eines anderen Programms nicht
    let mut p = kern::Projekt::oeffnen(&d.app.projekt().unwrap().pfad).unwrap();
    let fremd = p.durchgang_beginnen("Anderes", "x").unwrap();
    drop(p);
    let f = rufen(&d.q, "durchgang_zuruecknehmen", json!({"durchgang": fremd})).unwrap_err();
    assert!(f.contains("Anderes"), "{f}");
}

#[test]
fn prueffaelle_regeln_und_zaehlungen() {
    let d = dorf(true);
    let nr = beginnen(&d);
    let ruf = |art: &str, mut a: Value| {
        a["durchgang"] = json!(nr);
        a["art"] = json!(art);
        a["begruendung"] = json!("steht so da");
        rufen(&d.q, "aendern", a)
    };
    let lesen = |name: &str, a: Value| rufen(&d.q, name, a);

    // Prüffälle: eine Einzelheit, dann der Rest der Art
    let arten = lesen("pruefstellen", json!({})).unwrap();
    let art = arten["arten"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["loesungen"][0] == "bestaetigen")
        .unwrap();
    let alle = lesen("pruefstellen", json!({"art": art["art"]})).unwrap();
    assert_eq!(alle["loesungen"][0], "bestaetigen");
    let eine = alle["faelle"][0]["fundstelle"].clone();
    let e = ruf(
        "prueffaelle",
        json!({"pruefart": art["art"], "loesung": "tauschen"}),
    )
    .unwrap_err();
    assert!(e.contains("bestaetigen"), "{e}");
    let wunsch = json!({"pruefart": art["art"], "loesung": "bestaetigen", "fundstellen": [eine]});
    assert_eq!(
        ruf("prueffaelle", wunsch.clone()).unwrap()["geaendert"],
        true
    );
    ruf("prueffaelle", wunsch).unwrap_err();
    let f = lesen("fundstelle_lesen", json!({"fundstelle": eine})).unwrap();
    assert_eq!(f["zu_pruefen"], true, "geprüft hat es kein Mensch: {f}");
    let rest = json!({"pruefart": art["art"], "loesung": "bestaetigen"});
    assert_eq!(ruf("prueffaelle", rest).unwrap()["geaendert"], true);
    lesen("pruefstellen", json!({"art": art["art"]})).unwrap_err();

    // Regeln
    let regeln = || lesen("regeln_lesen", json!({})).unwrap()["regeln"].clone();
    let vorher = regeln().as_array().unwrap().len();
    let neu = json!({"neu": {"muster": "danach", "bedeutung": "nachfolger"}});
    assert_eq!(ruf("regel_speichern", neu).unwrap()["geaendert"], true);
    let l = regeln();
    assert_eq!(l.as_array().unwrap().len(), vorher + 1);
    let id = l
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["muster"] == "danach")
        .unwrap()["regel"]
        .clone();
    // eine vorhandene Regel kann von einem Menschen sein
    let r = ruf("regel_loeschen", json!({"regel": id})).unwrap();
    assert_eq!(r["geaendert"], false);
    ruf(
        "regel_speichern",
        json!({"neu": {"muster": "x", "bedeutung": "y"}}),
    )
    .unwrap_err();

    // Zählungen
    let u = lesen("projekt_uebersicht", json!({})).unwrap();
    let alt = u["zaehlungen"][0]["zaehlung"].clone();
    ruf(
        "zaehlung_anlegen",
        json!({"neu": {"name": "Neu 1900", "von": 1900}}),
    )
    .unwrap();
    ruf("zaehlung_anlegen", json!({"neu": {"name": "Neu 1900"}})).unwrap_err();
    let beide = json!({"zaehlungen": [alt, "Neu 1900"]});
    let z = lesen("zuordnungen_lesen", beide.clone()).unwrap();
    assert_eq!(z["insgesamt"], 0);
    lesen("zuordnungen_lesen", json!({"zaehlungen": [alt, alt]})).unwrap_err();
    ruf("zuordnungen_bestaetigen", beide).unwrap_err();
    let h = |z: &Value, n: &str| json!({"nummer": n, "zaehlung": z});
    let e = ruf(
        "zuordnung_setzen",
        json!({"haeuser": [h(&alt, "102"), h(&json!("Neu 1900"), "5")], "stand": "sicher"}),
    )
    .unwrap_err();
    assert!(e.contains("Kein Haus „5“"), "{e}");

    let r = lesen("durchgang_lesen", json!({"durchgang": nr})).unwrap();
    assert_eq!(r["davon_aenderungen_ungeprueft"], 4, "{r}");
    let r = rufen(&d.q, "durchgang_zuruecknehmen", json!({"durchgang": nr})).unwrap();
    assert_eq!(r["aenderungen_zurueckgenommen"], 4);
    assert_eq!(lesen("pruefstellen", json!({})).unwrap(), arten);
}

#[test]
fn uebergabe_aus_dem_lesepult_einlesen() {
    let d = dorf(true);
    let p = d.app.projekt().unwrap();
    let schreiben = |nummer: i64, ziel: &str, titel: &str| {
        let mut i = gemeinsam::brandkataster(ziel);
        i["titel"] = json!(titel);
        let kurz = i["herkunft"].as_str().unwrap()[..8].to_owned();
        let name = format!("haselbronn.{kurz}.aufbereitung.json");
        let text = json!({
            "format": "lesepult-aufbereitung/2", "nummer": nummer,
            "erzeugt": "2027-01-10T14:05:00",
            "pruefsumme": kern::lesepult::pruefsumme(&i), "inhalt": i,
        });
        std::fs::write(d.dir.path().join(&name), text.to_string()).unwrap();
        name
    };
    let hier = p.projekt.projekt_kennung().unwrap();
    let nr = beginnen(&d);
    let lesen = || rufen(&d.q, "lesepult_lesen", json!({})).unwrap();
    let ein = |mut a: Value| {
        a["durchgang"] = json!(nr);
        a["begruendung"] = json!("vom Nutzer gewünscht");
        rufen(&d.q, "lesepult_einlesen", a)
    };

    // für ein anderes Projekt bestimmt: nicht ohne den Nutzer
    let name = schreiben(1, &"0".repeat(32), "Fremd");
    assert!(lesen()["uebergaben"][0]["geht_nicht"].is_string());
    ein(json!({"datei": name})).unwrap_err();

    schreiben(1, &hier, "Musterdorf");
    let l = lesen();
    assert_eq!(l["uebergaben"][0]["zum_ersten_mal"], true, "{l}");
    assert_eq!(l["uebergaben"][0]["datei"], name);
    assert!(l["uebergaben"][0].get("geht_nicht").is_none(), "{l}");
    for falsch in [
        json!({"datei": "../haselbronn.hausgeschichte"}),
        json!({"datei": name, "zaehlungen": [{"name": "gibt es nicht"}]}),
        json!({"datei": name, "baende": [{"band": "gibt es nicht"}]}),
    ] {
        ein(falsch).unwrap_err();
    }
    let r = ein(json!({"datei": name})).unwrap();
    assert!(r["neue_eintraege"].as_u64().unwrap() > 0, "{r}");
    let l = lesen();
    assert_eq!(l["projekte"][0]["titel"], "Musterdorf");
    assert_eq!(l["uebergaben"][0]["geht_nicht"], "schon eingelesen");
    ein(json!({"datei": name})).unwrap_err();

    // Schalter gilt gleich, das Entfernen ist immer nur ein Vorschlag
    let ruf = |art: &str, mut a: Value| {
        a["durchgang"] = json!(nr);
        a["art"] = json!(art);
        a["begruendung"] = json!("x");
        a["lesepult"] = l["projekte"][0]["lesepult"].clone();
        rufen(&d.q, "aendern", a)
    };
    ruf("lesepult_schalter", json!({"an": false})).unwrap();
    assert_eq!(lesen()["projekte"][0]["uebernimmt_von_selbst"], false);
    let r = ruf("lesepult_entfernen", json!({})).unwrap();
    assert_eq!(r["geaendert"], false);

    let r = rufen(&d.q, "durchgang_zuruecknehmen", json!({"durchgang": nr})).unwrap();
    assert_eq!(r["aenderungen_zurueckgenommen"], 2, "{r}");
    assert!(lesen()["projekte"].as_array().unwrap().is_empty());
}

/// Eine hier und im Lesepult verschieden geänderte Angabe wird zur Frage.
#[test]
fn frage_aus_dem_lesepult_beantworten() {
    let d = dorf(true);
    let pfad = d.app.projekt().unwrap().pfad.clone();
    let hier = d.app.projekt().unwrap().projekt.projekt_kennung().unwrap();
    let mut i = gemeinsam::brandkataster(&hier);
    let schreiben = |nummer: i64, i: &Value| {
        let kurz = &i["herkunft"].as_str().unwrap()[..8];
        let name = format!("haselbronn.{kurz}.aufbereitung.json");
        let text = json!({
            "format": "lesepult-aufbereitung/2", "nummer": nummer,
            "erzeugt": "2027-01-10T14:05:00",
            "pruefsumme": kern::lesepult::pruefsumme(i), "inhalt": i,
        });
        std::fs::write(d.dir.path().join(&name), text.to_string()).unwrap();
        name
    };
    let nr = beginnen(&d);
    let ein = |name: &str| {
        rufen(
            &d.q,
            "lesepult_einlesen",
            json!({"durchgang": nr, "datei": name, "begruendung": "gewünscht"}),
        )
        .unwrap()
    };
    ein(&schreiben(1, &i));
    let mut p = kern::Projekt::oeffnen(&pfad).unwrap();
    let q = p
        .quellen_info()
        .unwrap()
        .into_iter()
        .find(|q| q.aus_lesepult)
        .unwrap();
    let f = p.fundstellen_der_quelle(q.id, false).unwrap()[0].id;
    let mut e = p.erfassung_von(f).unwrap().unwrap();
    e.haus = "55".into();
    p.fundstelle_speichern(Some(f), &e).unwrap();
    drop(p);
    for x in i["eintraege"].as_array_mut().unwrap() {
        x["haus"]["nummer"] = json!("56");
    }
    let r = ein(&schreiben(2, &i));
    assert!(r["offene_fragen"].as_u64().unwrap() > 0, "{r}");
    let l = rufen(&d.q, "lesepult_lesen", json!({})).unwrap();
    let frage = l["fragen"][0].clone();
    let antworten: Vec<&str> = frage["antworten"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["antwort"].as_str().unwrap())
        .collect();
    assert_eq!(antworten, ["hier", "lesepult"], "{frage}");
    let ruf = |antwort: &str| {
        rufen(
            &d.q,
            "aendern",
            json!({"durchgang": nr, "art": "lesepult_antwort", "begruendung": "x",
                "frage": frage["frage"], "antwort": antwort}),
        )
    };
    ruf("vielleicht").unwrap_err();
    // überschriebe, was ein Mensch geändert hat
    assert_eq!(ruf("lesepult").unwrap()["geaendert"], false);
    assert_eq!(ruf("hier").unwrap()["geaendert"], true);
    let danach = rufen(&d.q, "lesepult_lesen", json!({})).unwrap();
    assert!(!danach["fragen"].as_array().unwrap().contains(&frage));
}
