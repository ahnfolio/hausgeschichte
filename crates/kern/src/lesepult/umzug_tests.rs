//! Umzug einer Quelle ins Lesepult und zurück. Was zurückkommt, bilden die meisten Tests hier
//! nach ([`zurueck`]); zwei Dateien hat der Code des Lesepults selbst geschrieben.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use rusqlite::params;
use serde_json::{Value, json};

use super::ausleihe::{Rueckgabe, ist_ausleihe};
use super::datei::{Uebergabe, lesen_aus};
use super::projekte::Lage;
use super::pruefsumme;
use crate::schreiben::Schreiber;
use crate::{
    Folge, FundstelleId, NeueFundstelle, NeuePerson, NeueQuelle, NeuesEreignis, NeuesGebaeude,
    Projekt, QuelleId, Result,
};

struct Dorf {
    dir: tempfile::TempDir,
    p: Projekt,
    quelle: i64,
}

fn nennung(
    s: &Schreiber,
    f: FundstelleId,
    platz: u32,
    typ: &str,
    name: (&str, &str),
    rest: impl Fn(&mut NeuesEreignis),
) -> Result<()> {
    let haus = s.haus("12")?;
    let person = s.person_anlegen(&NeuePerson {
        vorname: name.0.into(),
        nachname: name.1.into(),
        ..Default::default()
    })?;
    let mut e = NeuesEreignis {
        person,
        haus: Some(haus),
        typ: typ.into(),
        jahr: None,
        datum_text: None,
        datum: None,
        reihenfolge: Some(platz),
        name_original: None,
        beruf: None,
        zusatz: None,
        notizen: None,
        folge: None,
    };
    rest(&mut e);
    s.tx.execute(
        "UPDATE persons SET beruf = ?1, zusatz = ?2 WHERE id = ?3",
        params![e.beruf, e.zusatz, person.0],
    )?;
    s.ereignis_anlegen(&e, f)?;
    Ok(())
}

/// Ein erfundenes Brandkataster: alles, was umziehen kann.
fn dorf() -> Dorf {
    let dir = tempfile::tempdir().unwrap();
    let mut p = Projekt::neu(&dir.path().join("a.hausgeschichte")).unwrap();
    let quelle = p
        .transaktion(|s| {
            let q = s.quelle_anlegen(&NeueQuelle {
                titel: "Musterbuch".into(),
                typ: Some("Brandkataster".into()),
                ..Default::default()
            })?;
            let fund = |q: QuelleId, angabe: &str, z: u32, text: Option<&str>| {
                let haus = Some(s.haus("12")?);
                s.fundstelle_anlegen(&NeueFundstelle {
                    quelle: q,
                    haus,
                    angabe: angabe.into(),
                    originaltext: text.map(String::from),
                    zeilen: Some((z, z)),
                    pruefgruende: Vec::new(),
                    lage: None,
                    bemerkung: Some("Bemerkung von hier".into()),
                })
            };
            let gebaeude = |f, name: &str, fl, text: Option<&str>, datum: Option<&str>| {
                s.gebaeude_anlegen(&NeuesGebaeude {
                    fundstelle: f,
                    haus: Some(s.haus("12")?),
                    bezeichnung: name.into(),
                    wert_fl: fl,
                    wert_text: text.map(String::from),
                    datum_text: datum.map(String::from),
                    datum: None,
                })
            };
            let a = fund(
                q,
                "Nr. 12",
                1,
                Some("12 Joh. Muster, Bauer\nu. Anna Muster Witwe\nnun Adam Probe"),
            )?;
            nennung(s, a, 1, "Besitzer", ("Johann", "Muster"), |e| {
                e.jahr = Some(1805);
                e.datum_text = Some("1805".into());
                e.beruf = Some("Bauer".into());
            })?;
            nennung(s, a, 2, "Besitzer", ("Anna", "Muster"), |e| {
                e.jahr = Some(1805);
                e.zusatz = Some("Witwe".into());
                e.folge = Some(Folge::Gemeinsam);
            })?;
            nennung(s, a, 3, "Besitzer", ("Adam", "Probe"), |e| {
                e.jahr = Some(1810);
                e.datum_text = Some("11. Juny 1810".into());
                e.folge = Some(Folge::Nachfolger);
            })?;
            gebaeude(
                a,
                "Wohnhaus",
                Some(1400),
                Some("1.400 fl. 30 kr."),
                Some("1805"),
            )?;
            gebaeude(a, "Wohnhaus", Some(1500), None, Some("1. März 1812"))?;
            gebaeude(a, "Scheune", Some(50), Some("50 fl."), None)?;
            let b = fund(
                q,
                "Nr. 13",
                5,
                Some("13 ders. 1800\nVater Georg Beispiel, Weber"),
            )?;
            nennung(s, b, 1, "Eintritt", ("", "Beispiel"), |e| {
                e.jahr = Some(1800)
            })?;
            nennung(s, b, 2, "Vater", ("Georg", "Beispiel"), |e| {
                e.beruf = Some("Weber".into());
            })?;
            let c = fund(q, "Nr. 14", 8, Some("300 Rthl."))?;
            gebaeude(c, "Mühle", None, Some("300 Rthl."), None)?;
            fund(q, "Nr. 15", 9, Some("unbewohnt"))?;
            let e = fund(q, "Nr. 16", 11, None)?;
            nennung(s, e, 1, "Besitzer", ("Eva", "Ohnetext"), |_| {})?;
            Ok(q.0)
        })
        .unwrap();
    Dorf { dir, p, quelle }
}

/// Alle Dateien der geschriebenen Projektdatei.
fn auspacken(pfad: &Path) -> BTreeMap<String, Value> {
    let mut z = zip::ZipArchive::new(File::open(pfad).unwrap()).unwrap();
    (0..z.len())
        .map(|i| {
            let mut f = z.by_index(i).unwrap();
            let mut t = String::new();
            f.read_to_string(&mut t).unwrap();
            let name = f.name().unwrap().into_owned();
            (name, serde_json::from_str(&t).unwrap())
        })
        .collect()
}

const KENNUNGEN: &str = "Abschrift/_aufbereitung/kennungen.json";
const SEITE: &str = "Abschrift/Musterbuch/Teil 001.json";

impl Dorf {
    fn umziehen(&mut self) -> BTreeMap<String, Value> {
        let ziel = self.dir.path().join("x.lesepult");
        self.p.quelle_umziehen(self.quelle, &ziel).unwrap();
        auspacken(&ziel)
    }

    /// Umgezogen, und was das Lesepult daraus unverändert zurückgäbe.
    fn hin_und_zurueck(&mut self) -> Value {
        zurueck(&self.umziehen())
    }

    fn zurueck(&mut self, i: &Value) -> Rueckgabe {
        self.p.ausleihe_zuruecknehmen(&uebergabe(i)).unwrap()
    }

    fn zahl(&self, sql: &str) -> i64 {
        self.p.conn.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    fn text(&self, sql: &str) -> Option<String> {
        self.p.conn.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    /// Alles außer dem, was sich ein Umzug merkt.
    fn stand(&self) -> String {
        let mut e = self.p.exportieren("x").unwrap();
        e.erzeugt = String::new();
        let mut t = crate::als_json(&e);
        for sql in [
            "SELECT group_concat(id || '|' || person_id || '|' || typ || '|' || ifnull(jahr, '') || '|' \
             || ifnull(datum_text, '') || '|' || ifnull(datum, '') || '|' || ifnull(reihenfolge, '') \
             || '|' || ifnull(name_original, '') || '|' || ifnull(beruf, '') || '|' \
             || ifnull(zusatz, '') || '|' || ifnull(folge, ''), char(10)) FROM events",
            "SELECT group_concat(id || '|' || bezeichnung || '|' || ifnull(wert_fl, '') || '|' \
             || ifnull(wert_text, '') || '|' || ifnull(datum_text, '') || '|' || ifnull(datum, ''), \
             char(10)) FROM buildings",
            "SELECT group_concat(id || '|' || angabe || '|' || ifnull(originaltext, '') || '|' \
             || ifnull(bemerkung, '') || '|' || status, char(10)) FROM citations",
        ] {
            t.push_str(&self.text(sql).unwrap());
        }
        t
    }
}

fn eigen(feld: &str, wert: &Value) -> Value {
    let mut w = json!({ "feld": feld, "wert": wert, "geschrieben": wert });
    if feld.ends_with("datum") {
        let t = wert.as_str().unwrap();
        let klar = t.len() == 4 || (t.len() == 10 && t.as_bytes()[4] == b'-');
        w["datum"] = json!(klar.then_some(t));
    }
    w
}

fn eigene(o: &Value) -> Vec<Value> {
    let werte = o["werte"].as_object();
    werte
        .into_iter()
        .flatten()
        .map(|(k, v)| eigen(k, v))
        .collect()
}

/// Was das Lesepult zurückgibt, solange dort niemand etwas ändert.
fn zurueck(d: &BTreeMap<String, Value>) -> Value {
    let k = &d[KENNUNGEN];
    let art = &d["Abschrift/_eintraege/arten.json"]["arten"][0];
    let mut eintraege = Vec::new();
    for (rel, bekannt) in k["seiten"].as_object().unwrap() {
        for e in d[&format!("Abschrift/{rel}")]["eintraege"]
            .as_array()
            .unwrap()
        {
            let b = &bekannt[e["id"].as_str().unwrap()];
            let kennung = |id: &Value| {
                let alle = b["nennungen"].as_array().unwrap();
                alle.iter().find(|n| n["id"] == *id).unwrap()["kennung"].clone()
            };
            let personen: Vec<Value> = e["personen"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| {
                    let besitzer = p["rolle"] == "Besitzer";
                    json!({
                        "kennung": kennung(&p["id"]), "rolle": p["rolle"], "rolle_name": p["rolle"],
                        "rolle_art": if besitzer { "besitzer" } else { "sonst" },
                        "vorname": p["vorname"], "name": p["name"], "geschrieben": "x",
                        "beruf": p["beruf"], "stand": p["stand"], "folge": p["folge"],
                        "herkunftsort": null, "wohnt": "unbekannt", "vater": null, "mutter": null,
                        "erschlossen": [], "namenshilfe": false, "pruefen": [], "werte": eigene(p),
                    })
                })
                .collect();
            let listen: Vec<Value> = e["listen"]["l-gebaeude"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|z| {
                    json!({ "liste": "l-gebaeude", "werte": eigene(z), "pruefen": [],
                            "kennung": b["listenzeilen"][z["id"].as_str().unwrap()] })
                })
                .collect();
            eintraege.push(json!({
                "kennung": b["kennung"], "band": "x", "seite": "1", "zeilen": [1],
                "art": e["art"], "datum": e["datum"], "haus": null, "pruefen": [],
                "ungeklaert": [], "personen": personen, "werte": [], "listen": listen,
            }));
        }
    }
    let felder: Vec<Value> = (art["felder"].as_array().unwrap().iter())
        .filter(|f| f["schluessel"].as_str().unwrap().starts_with("f-"))
        .map(|f| {
            json!({ "feld": f["schluessel"], "name": f["name"], "wo": f["wo"],
                    "form": f["form"], "bedeutet": f["bedeutet"] })
        })
        .collect();
    json!({
        "herkunft": k["herkunft"], "ziel": null, "titel": "x", "umfang": null,
        "nicht_gelesen": [], "zaehlungen": [], "baende": [], "eintraege": eintraege,
        "ehepaare": [], "menschen": [], "verschieden": [],
        "arten": [{ "art": "Brandkataster", "name": "Brandkataster", "felder": felder,
                    "listen": [{ "liste": "l-gebaeude", "name": "Gebäude" }] }],
    })
}

fn uebergabe(i: &Value) -> Uebergabe {
    let t = json!({ "format": "lesepult-aufbereitung/2", "nummer": 1,
        "erzeugt": "2027-01-10T14:05:00", "pruefsumme": pruefsumme(i), "inhalt": i });
    lesen_aus(t.to_string().as_bytes(), "x".into()).unwrap()
}

fn kurz(r: &Rueckgabe) -> Vec<(&str, &str, &str, usize)> {
    let mut aus: Vec<_> = (r.aenderungen.iter())
        .map(|a| (a.feld, a.alt.as_str(), a.neu.as_str(), a.anzahl))
        .collect();
    aus.sort_unstable();
    aus
}

const ZEILEN: &str = "SELECT (SELECT count(*) FROM persons) + (SELECT count(*) FROM events) \
                      + (SELECT count(*) FROM citations) + (SELECT count(*) FROM buildings)";

#[test]
fn alle_angaben_gehen_mit() {
    let mut d = dorf();
    let ziel = d.dir.path().join("y.lesepult");
    let u = d.p.quelle_umziehen(d.quelle, &ziel).unwrap();
    assert_eq!((u.fundstellen, u.nennungen, u.gebaeude), (5, 6, 4));
    assert!(d.p.quellen_info().unwrap()[0].umgezogen.is_some());
    let datei = d.umziehen();
    let v = &datei["lesepult.json"];
    assert_eq!((&v["format"], &v["fotos"]), (&json!(1), &json!(0)));
    let e = datei[SEITE]["eintraege"].as_array().unwrap();
    let a = &e[0];
    assert_eq!(
        (&a["art"], &a["datum"], &a["zeilen"]),
        (&json!("Brandkataster"), &json!("1805"), &json!([1, 2, 3]))
    );
    assert!(a.get("hausnummer").is_none(), "das Haus bleibt hier");
    assert_eq!(a["bemerkung"], "Nr. 12 · Haus 12");
    let p = |i: usize| {
        let mut p = a["personen"][i].clone();
        assert!(p["id"].is_string());
        p.as_object_mut().unwrap().remove("id");
        p
    };
    assert_eq!(
        p(0),
        json!({"rolle": "Besitzer", "vorname": "Johann", "name": "Muster", "beruf": "Bauer"})
    );
    assert_eq!(
        p(1),
        json!({"rolle": "Besitzer", "vorname": "Anna", "name": "Muster", "stand": "Witwe",
               "folge": "gemeinsam"})
    );
    assert_eq!(
        p(2),
        json!({"rolle": "Besitzer", "vorname": "Adam", "name": "Probe", "folge": "danach",
               "werte": {"f-datum": "11. Juny 1810"}})
    );
    let g: Vec<&Value> = (a["listen"]["l-gebaeude"].as_array().unwrap().iter())
        .map(|z| &z["werte"])
        .collect();
    assert_eq!(
        g,
        [
            &json!({"f-gebaeude": "Wohnhaus", "f-anschlag": "1.400 fl. 30 kr."}),
            &json!({"f-gebaeude": "Wohnhaus", "f-anschlag": "1500",
                    "f-gebaeude-datum": "1812-03-01"}),
            &json!({"f-gebaeude": "Scheune", "f-anschlag": "50 fl."}),
        ]
    );
    // „ders.“ ist hier schon aufgelöst; verknüpft ist nur die andere Zeile
    assert_eq!(e[1]["zeilen"], json!([5]));
    assert_eq!(e[1]["personen"][0]["rolle"], "Eintritt");
    assert_eq!(e[1]["datum"], "1800");
    assert_eq!(e[4]["datum"], Value::Null);
    let text = &datei[SEITE]["zeilen"];
    assert_eq!(text[7]["text"], "Eva Ohnetext", "ohne Wortlaut der Name");
    // ohne Datum soll das Lesepult nicht danach fragen
    let antworten = &datei["Abschrift/_aufbereitung/seiten/Musterbuch/Teil 001.json"]["antworten"];
    assert_eq!(antworten.as_array().unwrap().len(), 3);
    let k = &datei[KENNUNGEN];
    assert!(ist_ausleihe(k["herkunft"].as_str().unwrap()));
    let k = &k["seiten"]["Musterbuch/Teil 001.json"][a["id"].as_str().unwrap()];
    assert_eq!(k["nennungen"][0]["id"], a["personen"][0]["id"]);
    assert_eq!(k["nennungen"][0]["geschrieben"], "Johann Muster");
    assert_eq!(k["listenzeilen"].as_object().unwrap().len(), 3);
    let arten = &datei["Abschrift/_eintraege/arten.json"]["arten"][0];
    let rollen: Vec<&Value> = (arten["rollen"].as_array().unwrap().iter())
        .map(|r| &r["schluessel"])
        .collect();
    assert_eq!(rollen, ["Besitzer", "Eintritt", "Vater"]);
}

#[test]
fn unveraendert_zurueck_aendert_nichts() {
    let mut d = dorf();
    let vorher = d.stand();
    let i = d.hin_und_zurueck();
    let u = uebergabe(&i);
    assert_eq!(d.p.lesepult_lage(&u).unwrap(), Lage::Rueckgabe);
    let r = d.zurueck(&i);
    assert_eq!(
        r,
        Rueckgabe {
            titel: "Musterbuch".into(),
            alles: true,
            ..Default::default()
        }
    );
    assert_eq!(d.stand(), vorher);
    assert_eq!(d.p.lesepult_lage(&u).unwrap(), Lage::Unveraendert);
}

/// Jede Art von Änderung einmal.
fn viel_geaendert(i: &mut Value) {
    let a = &mut i["eintraege"][0];
    a["datum"] = json!("1806-02");
    a["personen"][0]["vorname"] = json!("Muster");
    a["personen"][0]["name"] = json!("Johannes");
    a["personen"][0]["beruf"] = json!("Halbbauer");
    a["personen"][1]["stand"] = Value::Null;
    a["personen"][1]["folge"] = Value::Null;
    a["personen"][2]["werte"] = json!([eigen("f-datum", &json!("1811-06-11"))]);
    a["listen"][0]["werte"][0] = eigen("f-anschlag", &json!("1.600 fl."));
    a["listen"][1]["werte"] = json!([
        eigen("f-gebaeude", &json!("Stadel")),
        eigen("f-anschlag", &json!("1500"))
    ]);
    let b = &mut i["eintraege"][1];
    b["personen"][1]["rolle"] = json!("Besitzer");
    b["personen"][1]["rolle_art"] = json!("besitzer");
}

#[test]
fn geaendertes_kommt_zurueck_und_nichts_doppelt() {
    let mut d = dorf();
    let mut i = d.hin_und_zurueck();
    let zeilen = d.zahl(ZEILEN);
    let vorher = d.stand();
    viel_geaendert(&mut i);
    let v = d.p.ausleihe_vorschau(&uebergabe(&i)).unwrap();
    assert_eq!(d.stand(), vorher, "die Vorschau schreibt nichts");
    let r = d.zurueck(&i);
    assert_eq!(r, v);
    assert_eq!(
        kurz(&r),
        [
            ("Beruf", "Bauer", "Halbbauer", 1),
            ("Datum", "11. Juny 1810", "1811-06-11", 1),
            ("Datum", "1805", "1806-02", 3),
            ("Datum", "1812-03-01", "", 1),
            ("Familienname", "Muster", "Johannes", 1),
            ("Gebäude", "Wohnhaus", "Stadel", 1),
            ("Rolle", "Vater", "Besitzer", 1),
            ("Vorname", "Johann", "Muster", 1),
            ("Wert", "1.400 fl. 30 kr.", "1.600 fl.", 1),
            ("Zur Person davor", "gemeinsam", "", 1),
            ("Zusatz", "Witwe", "", 1),
        ]
    );
    let wert = r.aenderungen.iter().find(|a| a.feld == "Wert").unwrap();
    assert_eq!(wert.wo.as_deref(), Some("Nr. 12"));
    assert!(r.behalten.is_empty(), "{:?}", r.behalten);
    assert_eq!(d.zahl(ZEILEN), zeilen, "nichts doppelt");
    let ereignis = "SELECT jahr || '/' || ifnull(datum, '-') || '/' || datum_text FROM events e \
                    JOIN persons p ON p.id = e.person_id WHERE p.nachname = ";
    assert_eq!(
        d.text(&format!("{ereignis}'Johannes'")).unwrap(),
        "1806/-/Februar 1806"
    );
    assert_eq!(
        d.text(&format!("{ereignis}'Probe'")).unwrap(),
        "1811/1811-06-11/11. Juni 1811"
    );
    assert_eq!(
        d.text(
            "SELECT group_concat(bezeichnung || ' ' || ifnull(wert_fl, '-'), ', ') FROM buildings"
        )
        .unwrap(),
        "Wohnhaus 1600, Stadel 1500, Scheune 50, Mühle -"
    );
    assert_eq!(
        d.text("SELECT beruf || '/' || vorname FROM persons WHERE nachname = 'Johannes'")
            .unwrap(),
        "Halbbauer/Muster",
        "der Beruf an der Person geht mit"
    );
    assert_eq!(
        d.text(
            "SELECT e.name_original FROM events e JOIN persons p ON p.id = e.person_id \
             WHERE p.nachname = 'Johannes'"
        )
        .unwrap(),
        "Johann Muster",
        "die Schreibweise der Quelle bleibt"
    );
    // noch einmal dasselbe, in einer neuen Datei
    let danach = d.stand();
    i["titel"] = json!("y");
    let r = d.zurueck(&i);
    assert!(r.aenderungen.is_empty() && r.behalten.is_empty(), "{r:?}");
    assert_eq!(d.stand(), danach);
    // und danach wieder eine Änderung, auch an Daten, die hier anders dastehen
    i["eintraege"][0]["datum"] = json!("1807");
    i["eintraege"][0]["personen"][2]["werte"] = json!([eigen("f-datum", &json!("1812"))]);
    let r = d.zurueck(&i);
    assert_eq!(
        kurz(&r),
        [
            ("Datum", "1806-02", "1807", 3),
            ("Datum", "1811-06-11", "1812", 1)
        ]
    );
    assert!(r.behalten.is_empty(), "{:?}", r.behalten);
}

#[test]
fn hier_geaendertes_bleibt() {
    let mut d = dorf();
    let mut i = d.hin_und_zurueck();
    d.p.conn
        .execute_batch(
            "UPDATE persons SET vorname = 'Hierher' WHERE nachname = 'Muster' AND vorname = 'Johann';
             UPDATE events SET jahr = 1799 WHERE jahr = 1805;
             UPDATE events SET beruf = 'Wirt' WHERE beruf = 'Bauer';
             UPDATE buildings SET wert_text = '7 fl.', wert_fl = 7 WHERE bezeichnung = 'Scheune';",
        )
        .unwrap();
    let vorher = d.stand();
    let a = &mut i["eintraege"][0];
    a["personen"][0]["vorname"] = json!("Dorthin");
    a["personen"][0]["beruf"] = json!("Müller");
    a["personen"][0]["werte"] = json!([eigen("f-datum", &json!("1820"))]);
    a["listen"][2]["werte"][0] = eigen("f-anschlag", &json!("90 fl."));
    let r = d.zurueck(&i);
    assert!(r.aenderungen.is_empty(), "{r:?}");
    assert_eq!(
        r.behalten,
        [
            "Beruf von Hierher Muster: hier „Wirt“, im Lesepult „Müller“",
            "Datum von Hierher Muster: hier „1799“, im Lesepult „1820“",
            "Wert von Scheune (Nr. 12): hier „7 fl.“, im Lesepult „90 fl.“",
            "Vorname von Hierher Muster: hier „Hierher“, im Lesepult „Dorthin“",
        ]
    );
    assert_eq!(d.stand(), vorher);
    // einmal genannt genügt
    i["titel"] = json!("y");
    assert!(d.zurueck(&i).behalten.is_empty());
}

#[test]
fn neues_wird_genannt_und_nicht_angelegt() {
    let mut d = dorf();
    let mut i = d.hin_und_zurueck();
    let vorher = d.stand();
    let a = &mut i["eintraege"][0];
    let mut person = a["personen"][0].clone();
    person["kennung"] = json!("0".repeat(32));
    a["personen"].as_array_mut().unwrap().push(person);
    let mut zeile = a["listen"][0].clone();
    zeile["kennung"] = json!("1".repeat(32));
    a["listen"].as_array_mut().unwrap().push(zeile);
    let r = d.zurueck(&i);
    assert_eq!((r.neue_personen, r.neue_gebaeude, r.fehlen_dort), (1, 1, 0));
    assert_eq!(d.stand(), vorher);
}

#[test]
fn im_lesepult_geloeschtes_bleibt_hier() {
    let mut d = dorf();
    let mut i = d.hin_und_zurueck();
    let vorher = d.stand();
    i["eintraege"].as_array_mut().unwrap().remove(1);
    i["eintraege"][0]["listen"]
        .as_array_mut()
        .unwrap()
        .remove(0);
    let r = d.zurueck(&i);
    assert_eq!((r.fehlen_dort, r.aenderungen.len()), (3, 0));
    // eine nicht lesbare Seite ist nicht gelöscht
    i["nicht_gelesen"] = json!([{ "band": "x", "seite": "2" }]);
    assert_eq!(d.zurueck(&i).fehlen_dort, 0);
    assert_eq!(d.stand(), vorher);
}

/// Hat der Eintrag dort eine andere Art, fehlen nur deren Felder. Gelöscht hat niemand etwas.
#[test]
fn andere_art_loescht_nichts() {
    let mut d = dorf();
    let mut i = d.hin_und_zurueck();
    let vorher = d.stand();
    i["eintraege"][0]["art"] = json!("Notiz");
    for p in i["eintraege"][0]["personen"].as_array_mut().unwrap() {
        p["werte"] = json!([]);
    }
    let r = d.zurueck(&i);
    assert!(r.aenderungen.is_empty(), "{r:?}");
    assert_eq!(d.stand(), vorher);
}

#[test]
fn offenes_aendert_nichts() {
    let mut d = dorf();
    let mut i = d.hin_und_zurueck();
    let vorher = d.stand();
    let a = &mut i["eintraege"][0];
    a["datum"] = json!("1900");
    a["pruefen"] = json!([{ "feld": "datum", "grund": "unsicher" }]);
    a["personen"][0]["vorname"] = json!("Vielleicht");
    a["personen"][0]["pruefen"] = json!([{ "feld": "vorname", "grund": "mehrdeutig" }]);
    a["personen"][1]["stand"] = json!("Erben");
    a["personen"][1]["erschlossen"] = json!(["stand"]);
    a["listen"][0]["werte"][0] = eigen("f-anschlag", &json!("9 fl."));
    a["listen"][0]["pruefen"] = json!([{ "feld": "f-anschlag", "grund": "unsicher" }]);
    let r = d.zurueck(&i);
    // Vorname, Anschlag und dreimal das Datum des Eintrags
    assert_eq!((r.offen, r.aenderungen.len()), (5, 0), "{r:?}");
    assert_eq!(d.stand(), vorher);
}

#[test]
fn reihenfolge_kommt_mit() {
    let mut d = dorf();
    let mut i = d.hin_und_zurueck();
    let namen = "SELECT group_concat(p.vorname, ', ' ORDER BY e.reihenfolge) FROM events e \
                 JOIN persons p ON p.id = e.person_id JOIN event_citations ec ON ec.event_id = e.id \
                 JOIN citations c ON c.id = ec.citation_id WHERE c.angabe = 'Nr. 12'";
    i["eintraege"][0]["personen"]
        .as_array_mut()
        .unwrap()
        .swap(1, 2);
    let r = d.zurueck(&i);
    assert_eq!((r.umgeordnet, r.aenderungen.len()), (1, 0));
    assert_eq!(d.text(namen).unwrap(), "Johann, Adam, Anna");
    i["titel"] = json!("y");
    assert_eq!(d.zurueck(&i).umgeordnet, 0);
    // hier umgeordnet: Das bleibt
    d.p.conn
        .execute(
            "UPDATE events SET reihenfolge = 9 WHERE person_id = \
             (SELECT id FROM persons WHERE vorname = 'Johann')",
            [],
        )
        .unwrap();
    i["eintraege"][0]["personen"]
        .as_array_mut()
        .unwrap()
        .swap(1, 2);
    assert_eq!(d.zurueck(&i).umgeordnet, 0);
    assert_eq!(d.text(namen).unwrap(), "Adam, Anna, Johann");
}

#[test]
fn verschieden_genannte_person_bleibt() {
    let mut d = dorf();
    // Johann und Anna sind hier eine Person
    d.p.conn
        .execute(
            "UPDATE events SET person_id = (SELECT id FROM persons WHERE vorname = 'Johann') \
             WHERE person_id = (SELECT id FROM persons WHERE vorname = 'Anna')",
            [],
        )
        .unwrap();
    let mut i = d.hin_und_zurueck();
    let vorher = d.stand();
    i["eintraege"][0]["personen"][0]["vorname"] = json!("Eins");
    i["eintraege"][0]["personen"][1]["vorname"] = json!("Zwei");
    let r = d.zurueck(&i);
    assert_eq!(
        r.behalten,
        ["Vorname von Johann Muster: im Lesepult verschieden (Eins, Zwei)"]
    );
    assert!(r.aenderungen.is_empty());
    assert_eq!(d.stand(), vorher);
}

#[test]
fn eine_person_verliert_nie_ihren_ganzen_namen() {
    let mut d = dorf();
    let mut i = d.hin_und_zurueck();
    let vorher = d.stand();
    let eva = &mut i["eintraege"][4]["personen"][0];
    eva["vorname"] = Value::Null;
    eva["name"] = Value::Null;
    let r = d.zurueck(&i);
    assert_eq!((r.behalten.len(), r.aenderungen.len()), (2, 0));
    assert_eq!(d.stand(), vorher);
}

#[test]
fn hier_geloeschtes_bleibt_geloescht() {
    let mut d = dorf();
    let mut i = d.hin_und_zurueck();
    d.p.conn
        .execute_batch(
            "DELETE FROM events WHERE beruf = 'Bauer'; DELETE FROM buildings WHERE bezeichnung = 'Scheune';",
        )
        .unwrap();
    let vorher = d.stand();
    i["eintraege"][0]["personen"][0]["beruf"] = json!("Wirt");
    i["eintraege"][0]["listen"][2]["werte"][0] = eigen("f-anschlag", &json!("9 fl."));
    let r = d.zurueck(&i);
    assert!(r.aenderungen.is_empty() && r.behalten.is_empty(), "{r:?}");
    assert_eq!((r.neue_personen, r.neue_gebaeude, r.fehlen_dort), (0, 0, 0));
    assert_eq!(d.stand(), vorher);
}

/// Vor dem Umzug mit allen Angaben gab es das Ausleihen: Davon kommen nur Namen und Berufe.
#[test]
fn fruehere_ausleihe_bringt_nur_namen_und_berufe() {
    let mut d = dorf();
    let mut i = d.hin_und_zurueck();
    d.p.conn
        .execute_batch(
            "UPDATE ausleihen SET alles = 0; DELETE FROM ausleihe_gebaeude; \
             UPDATE ausleihe_nennungen SET eintrag = '', platz = 0, \
             stand = json_remove(stand, '$.rolle', '$.datum', '$.zusatz', '$.folge', \
                                 '$.datum_am_eintrag');",
        )
        .unwrap();
    viel_geaendert(&mut i);
    i["eintraege"][1]["personen"][1]["beruf"] = Value::Null;
    let r = d.zurueck(&i);
    assert!(!r.alles);
    assert_eq!(
        kurz(&r),
        [
            ("Beruf", "Bauer", "Halbbauer", 1),
            ("Familienname", "Muster", "Johannes", 1),
            ("Vorname", "Johann", "Muster", 1),
        ]
    );
    assert_eq!((r.neue_gebaeude, r.fehlen_dort, r.umgeordnet), (0, 0, 0));
}

#[test]
fn wird_nie_wie_ein_lesepult_projekt_eingelesen() {
    let mut d = dorf();
    let i = d.hin_und_zurueck();
    let u = uebergabe(&i);
    assert!(d.p.lesepult_uebernehmen(&u, None).is_err());
    assert_eq!(dorf().p.lesepult_lage(&u).unwrap(), Lage::FremdeAusleihe);
}

#[test]
fn gescheitertes_schreiben_merkt_sich_nichts() {
    let mut d = dorf();
    let ziel = d.dir.path().join("gibt/es/nicht.lesepult");
    assert!(d.p.quelle_umziehen(d.quelle, &ziel).is_err());
    assert_eq!(d.zahl("SELECT count(*) FROM ausleihen"), 0);
}

/// Alle Kennungen in der Reihenfolge der Seiten: So passt eine Datei des Lesepults, die zu einem
/// früheren Umzug desselben Dorfs gehört, zu dem von eben.
fn reihe(d: &BTreeMap<String, Value>) -> Vec<String> {
    let k = &d[KENNUNGEN];
    let mut aus = vec![k["herkunft"].clone()];
    for (rel, bekannt) in k["seiten"].as_object().unwrap() {
        for e in d[&format!("Abschrift/{rel}")]["eintraege"]
            .as_array()
            .unwrap()
        {
            let b = &bekannt[e["id"].as_str().unwrap()];
            aus.push(b["kennung"].clone());
            aus.extend(
                b["nennungen"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|n| n["kennung"].clone()),
            );
            for z in e["listen"]["l-gebaeude"].as_array().into_iter().flatten() {
                aus.push(b["listenzeilen"][z["id"].as_str().unwrap()].clone());
            }
        }
    }
    aus.iter()
        .map(|k| k.as_str().unwrap().to_string())
        .collect()
}

/// Schreibt das Dorf für den Code des Lesepults: `UMZUG=ordner cargo test -p kern umzug_schreiben
/// -- --ignored`. Was der daraus macht, liegt unter `tests/daten/umzug-*.json`.
#[test]
#[ignore]
fn umzug_schreiben() {
    let ordner = std::env::var("UMZUG").unwrap();
    let mut d = dorf();
    let ziel = Path::new(&ordner).join("umzug.lesepult");
    d.p.quelle_umziehen(d.quelle, &ziel).unwrap();
    let kennungen = serde_json::to_string_pretty(&reihe(&auspacken(&ziel))).unwrap();
    std::fs::write(Path::new(&ordner).join("umzug-kennungen.json"), kennungen).unwrap();
}

/// Eine Datei, die das Lesepult geschrieben hat, mit den Kennungen des Umzugs von eben.
fn vom_lesepult(datei: &str, d: &BTreeMap<String, Value>) -> Value {
    let daten = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/daten");
    let lesen = |name: &str| std::fs::read_to_string(daten.join(name)).unwrap();
    let damals: Vec<String> = serde_json::from_str(&lesen("umzug-kennungen.json")).unwrap();
    let heute = reihe(d);
    assert_eq!(damals.len(), heute.len());
    let text = damals
        .iter()
        .zip(&heute)
        .fold(lesen(datei), |t, (alt, neu)| t.replace(alt, neu));
    serde_json::from_str::<Value>(&text).unwrap()["inhalt"].clone()
}

#[test]
fn datei_des_lesepults_unveraendert() {
    let mut d = dorf();
    let vorher = d.stand();
    let dort = d.umziehen();
    let r = d.zurueck(&vom_lesepult(
        "umzug-1-unveraendert.aufbereitung.json",
        &dort,
    ));
    assert!(r.aenderungen.is_empty() && r.behalten.is_empty(), "{r:?}");
    assert_eq!(
        (r.offen, r.neue_personen, r.neue_gebaeude, r.fehlen_dort),
        (0, 0, 0, 0)
    );
    assert_eq!(d.stand(), vorher);
}

#[test]
fn datei_des_lesepults_geaendert() {
    let mut d = dorf();
    let zeilen = d.zahl(ZEILEN);
    let dort = d.umziehen();
    let r = d.zurueck(&vom_lesepult("umzug-2-geaendert.aufbereitung.json", &dort));
    assert_eq!(
        kurz(&r),
        [
            ("Beruf", "Bauer", "Halbbauer", 1),
            ("Datum", "11. Juny 1810", "1811-06-11", 1),
            ("Datum", "1805", "1806", 3),
            ("Datum", "1812-03-01", "1813", 1),
            ("Familienname", "Muster", "Johann", 1),
            ("Gebäude", "Scheune", "Stadel", 1),
            ("Vorname", "Johann", "Muster", 1),
            ("Wert", "1.400 fl. 30 kr.", "1.600 fl.", 1),
            ("Zusatz", "Witwe", "Wittib", 1),
        ]
    );
    assert!(r.behalten.is_empty() && r.offen == 0, "{r:?}");
    assert_eq!(d.zahl(ZEILEN), zeilen, "nichts doppelt");
}
