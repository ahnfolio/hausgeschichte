//! Eigene Eintragsarten (Format 2). Die Dateien hat der Code des Lesepults geschrieben: erst nur
//! eine Taufe (Format 1), dann ein Brandkataster dazu, dann dasselbe geändert.

use serde_json::{Value, json};

use super::datei::{lesen_aus, pruefsumme};
use super::tests::{eintrag, inhalt, person};
use super::*;
use crate::ansicht::tests::beispiel;
use crate::{Besitzer, Folge, FundstelleDetail, Projekt, als_json, wertgeschichte};

const NUR_TAUFE: &str = include_str!("../../tests/daten/lesepult-arten-1.aufbereitung.json");
const KATASTER: &str = include_str!("../../tests/daten/lesepult-arten-2.aufbereitung.json");
const GEAENDERT: &str = include_str!("../../tests/daten/lesepult-arten-3.aufbereitung.json");

fn aus(text: &str) -> Uebergabe {
    lesen_aus(text.as_bytes(), "x".into()).unwrap()
}

/// Die Brandkataster-Datei mit anderem Inhalt.
fn anders(nummer: i64, aendern: impl FnOnce(&mut Value)) -> Uebergabe {
    let mut d: Value = serde_json::from_str(KATASTER).unwrap();
    aendern(&mut d["inhalt"]);
    d["nummer"] = json!(nummer);
    d["pruefsumme"] = json!(pruefsumme(&d["inhalt"]));
    aus(&d.to_string())
}

fn projekt() -> (tempfile::TempDir, Projekt) {
    let dir = tempfile::tempdir().unwrap();
    let p = Projekt::neu(&dir.path().join("a.hausgeschichte")).unwrap();
    (dir, p)
}

fn erstes(p: &mut Projekt, u: &Uebergabe) -> Bericht {
    let z = p.lesepult_vorschau(u).unwrap().zuordnung();
    p.lesepult_uebernehmen(u, Some(&z)).unwrap()
}

fn weiter(p: &mut Projekt, u: &Uebergabe) -> Bericht {
    p.lesepult_uebernehmen(u, None).unwrap()
}

/// Die Fundstelle der Art in Haus 12.
fn fund(p: &Projekt, art: &str) -> FundstelleDetail {
    p.haus_ansicht("12")
        .unwrap()
        .unwrap()
        .quellen
        .into_iter()
        .flat_map(|q| q.fundstellen)
        .find(|f| f.lesepult.as_ref().is_some_and(|l| l.art == art))
        .unwrap()
}

fn folge(p: &Projekt) -> Vec<Besitzer> {
    p.haus_ansicht("12").unwrap().unwrap().besitzerfolge()
}

/// Bezeichnung, Gulden, Wortlaut, Datum.
type Zeile = (String, Option<i64>, Option<String>, Option<String>);

fn gebaeude(p: &Projekt) -> Vec<Zeile> {
    fund(p, "Brandkataster")
        .gebaeude
        .into_iter()
        .map(|g| (g.bezeichnung, g.wert_fl, g.wert_text, g.datum_text))
        .collect()
}

fn export(p: &Projekt) -> Value {
    serde_json::from_str(&als_json(&p.exportieren("x").unwrap())).unwrap()
}

#[test]
fn brandkataster_wird_eingetragen() {
    let (_d, mut p) = projekt();
    let ber = erstes(&mut p, &aus(KATASTER));
    assert_eq!((ber.neu, ber.fragen), (2, 0));
    let f = fund(&p, "Brandkataster");
    let l = f.lesepult.clone().unwrap();
    assert!(l.zaehlt && f.zaehlt() && f.lesepult_offen());
    let n: Vec<_> = f
        .nennungen
        .iter()
        .map(|n| (n.name(), n.rolle.as_str(), n.folge, n.jahr))
        .collect();
    assert_eq!(
        n,
        [
            ("Johann Muster".into(), "Besitzer", None, Some(1805)),
            (
                "Anna Muster".into(),
                "Besitzer",
                Some(Folge::Gemeinsam),
                Some(1805)
            ),
            (
                "Adam Probe".into(),
                "Besitzer",
                Some(Folge::Nachfolger),
                Some(1805)
            ),
        ]
    );
    assert_eq!(f.nennungen[0].beruf.as_deref(), Some("Bauer"));
    assert_eq!(f.nennungen[1].zusatz.as_deref(), Some("Witwe"));
    let ln = f.nennungen[1].lesepult.as_ref().unwrap();
    assert!(ln.wohnt_unbekannt && !ln.wohnt && ln.stand.is_none());
    // die dritte Zeile ist noch ganz ungelesen und steht nur im Prüfgrund
    let g = |a: &str, b, c: &str| {
        (
            a.to_string(),
            Some(b),
            Some(c.to_string()),
            Some("1805".to_string()),
        )
    };
    assert_eq!(
        gebaeude(&p),
        [
            g("Wohnhaus", 1400, "1.400 fl. 30 kr."),
            g("Scheune", 50, "50 fl.")
        ]
    );
    assert_eq!(
        f.pruefgruende,
        ["Lesepult: Gebäude: Kurzschrift, noch nicht gelesen"]
    );
    let angaben: Vec<_> = l
        .angaben
        .iter()
        .map(|a| format!("{}: {}", a.name, a.wert))
        .collect();
    assert_eq!(
        angaben,
        [
            "Klasse: 3",
            "Dachdeckung, Wohnhaus: Ziegel",
            "Abgang, Scheune: 1810"
        ]
    );
    // Besitzer stehen im Haus, auch wenn niemand sagt, ob sie dort wohnen
    let ohne: i64 = p
        .conn
        .query_row(
            "SELECT count(*) FROM events WHERE typ = 'Besitzer' AND haus_id IS NULL",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(ohne, 0);
}

#[test]
fn besitzer_und_werte_zaehlen_kirchenbuecher_nicht() {
    let (_d, mut p) = projekt();
    erstes(&mut p, &aus(KATASTER));
    let namen: Vec<_> = folge(&p).into_iter().map(|b| b.name).collect();
    assert_eq!(namen, ["Johann Muster", "Anna Muster", "Adam Probe"]);
    assert!(folge(&p)[0].belege.iter().all(|b| b.lesepult_offen));
    let w = wertgeschichte(&p.haus_ansicht("12").unwrap().unwrap());
    assert_eq!(w.zeilen.len(), 2);
    assert_eq!(w.quellen[0].jahr, Some(1805));
    assert!(w.zeilen[0].werte[0][0].lesepult_offen);
    let k = &p.haeuser_kurz().unwrap()[0];
    assert_eq!(k.erste.as_deref(), Some("Johann Muster"));
    assert_eq!(k.letzte.as_deref(), Some("Adam Probe"));
    let e = export(&p);
    assert_eq!(e["haeuser"].as_array().unwrap().len(), 1);
    let f = e["haeuser"][0]["fundstellen"].as_array().unwrap();
    assert_eq!(f.len(), 1, "die Taufe bleibt draußen");
    assert_eq!(f[0]["personen"].as_array().unwrap().len(), 3);
    assert_eq!(f[0]["gebaeude"][0]["wert_fl"], 1400);
    let namen: Vec<_> = e["personen"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert!(!namen.contains(&"Eva Muster"), "{namen:?}");
    assert!(namen.contains(&"Adam Probe"));
    let q = p.quellen_info().unwrap()[0].id;
    let z = p.fundstellen_der_quelle(q, false).unwrap();
    assert!(z.iter().all(|z| z.aus_lesepult));
    assert_eq!(z.iter().filter(|z| z.zaehlt).count(), 1);
}

#[test]
fn vermutetes_haus_zaehlt_erst_nach_der_bestaetigung() {
    let vermutet = |n, ja: bool| {
        anders(n, |i| {
            i["eintraege"][1]["haus"]["vermutet"] = json!(ja);
        })
    };
    let (_d, mut p) = projekt();
    erstes(&mut p, &vermutet(1, true));
    let f = fund(&p, "Brandkataster");
    assert!(!f.zaehlt());
    assert_eq!(f.nennungen.len(), 3, "zu sehen ist alles");
    assert!(folge(&p).is_empty());
    assert!(wertgeschichte(&p.haus_ansicht("12").unwrap().unwrap()).ist_leer());
    assert!(export(&p)["haeuser"].as_array().unwrap().is_empty());
    weiter(&mut p, &vermutet(2, false));
    assert_eq!(folge(&p).len(), 3);
    assert_eq!(export(&p)["haeuser"].as_array().unwrap().len(), 1);
    weiter(&mut p, &vermutet(3, true));
    assert!(folge(&p).is_empty());
}

#[test]
fn dieselbe_datei_noch_einmal_aendert_nichts() {
    let (_d, mut p) = projekt();
    erstes(&mut p, &aus(KATASTER));
    let vorher = (export(&p), gebaeude(&p), fund(&p, "Brandkataster"));
    let ber = weiter(&mut p, &anders(9, |_| {}));
    assert_eq!((ber.neu, ber.geaendert, ber.fragen), (0, 0, 0));
    assert_eq!(
        (export(&p), gebaeude(&p), fund(&p, "Brandkataster")),
        vorher
    );
}

#[test]
fn wechsel_von_format_1_behaelt_alles() {
    let (_d, mut p) = projekt();
    erstes(&mut p, &aus(NUR_TAUFE));
    let vorher = fund(&p, "Taufe");
    let mut e = p.erfassung_von(vorher.id).unwrap().unwrap();
    e.nennungen[1].beruf = "Wirt".into();
    p.fundstelle_speichern(Some(vorher.id), &e).unwrap();
    let vorher = fund(&p, "Taufe");
    let ber = weiter(&mut p, &aus(KATASTER));
    assert_eq!((ber.neu, ber.geaendert, ber.fragen), (1, 0, 0));
    assert_eq!(fund(&p, "Taufe"), vorher);
}

#[test]
fn geaendertes_brandkataster_kommt_nach() {
    let (_d, mut p) = projekt();
    erstes(&mut p, &aus(KATASTER));
    let vorher = fund(&p, "Brandkataster");
    let ber = weiter(&mut p, &aus(GEAENDERT));
    // die ungelesene Zeile fiel weg; sie war hier nie angelegt
    assert_eq!((ber.neu, ber.geaendert, ber.fragen), (0, 1, 0));
    let f = fund(&p, "Brandkataster");
    let ids =
        |f: &FundstelleDetail| -> Vec<i64> { f.nennungen.iter().map(|n| n.ereignis_id).collect() };
    assert_eq!(ids(&f), ids(&vorher));
    assert_eq!(f.nennungen[2].name(), "Probe Adam");
    let g = gebaeude(&p);
    assert_eq!((g[0].0.as_str(), g[0].1), ("Wohnhaus", Some(1500)));
    assert_eq!((g[1].0.as_str(), g[1].1), ("Stadel", Some(50)));
    assert!(!f.status_pruefen);
}

#[test]
fn hier_geaenderte_gebaeude_werden_gefragt() {
    let (_d, mut p) = projekt();
    erstes(&mut p, &aus(KATASTER));
    let id = fund(&p, "Brandkataster").id;
    let mut e = p.erfassung_von(id).unwrap().unwrap();
    assert_eq!(e.gebaeude.len(), 2);
    e.gebaeude[0].wert = "1.300 fl.".into();
    p.fundstelle_speichern(Some(id), &e).unwrap();
    // im Lesepult unverändert: bleibt, wie es hier steht
    assert_eq!(weiter(&mut p, &anders(5, |_| {})).fragen, 0);
    assert_eq!(gebaeude(&p)[0].1, Some(1300));
    let e = p.lesepult_entfernen_vorschau(&aus(KATASTER).inhalt.herkunft);
    assert_eq!(e.unwrap().geaendert.len(), 1);
    // auch dort geändert
    assert_eq!(weiter(&mut p, &aus(GEAENDERT)).fragen, 1);
    assert_eq!(gebaeude(&p)[0].1, Some(1300));
    let f = p.lesepult_fragen().unwrap().remove(0);
    assert_eq!(f.art, FrageArt::Feld);
    assert!(
        f.ueberschrift.starts_with("Wert von Wohnhaus: "),
        "{}",
        f.ueberschrift
    );
    assert_eq!(f.fundstelle, Some(id));
    p.lesepult_antworten(f.id, &Antwort::Lesepult).unwrap();
    assert_eq!(gebaeude(&p)[0].1, Some(1500));
    assert!(p.lesepult_fragen().unwrap().is_empty());
}

#[test]
fn entfallene_und_geloeschte_gebaeude_werden_gefragt() {
    let ohne = |n| {
        anders(n, |i| {
            i["eintraege"][1]["listen"]
                .as_array_mut()
                .unwrap()
                .remove(1);
        })
    };
    let (_d, mut p) = projekt();
    erstes(&mut p, &aus(KATASTER));
    for antwort in [Antwort::Hier, Antwort::Lesepult] {
        assert_eq!(weiter(&mut p, &ohne(5)).fragen, 1);
        assert_eq!(gebaeude(&p).len(), 2, "erst nach der Antwort");
        let f = p.lesepult_fragen().unwrap().remove(0);
        assert_eq!(f.art, FrageArt::GebaeudeEntfallen);
        assert!(f.ueberschrift.starts_with("Scheune, 50 fl. fehlt im"));
        p.lesepult_antworten(f.id, &antwort).unwrap();
        if antwort == Antwort::Hier {
            assert_eq!(gebaeude(&p).len(), 2);
            assert_eq!(weiter(&mut p, &ohne(6)).fragen, 0, "bleibt behalten");
            // im Lesepult wieder da: gilt wie vorher
            weiter(&mut p, &anders(7, |_| {}));
        }
    }
    assert_eq!(gebaeude(&p).len(), 1);
    // hier gelöscht
    let id = fund(&p, "Brandkataster").id;
    let mut e = p.erfassung_von(id).unwrap().unwrap();
    e.gebaeude.clear();
    p.fundstelle_speichern(Some(id), &e).unwrap();
    assert_eq!(weiter(&mut p, &ohne(8)).fragen, 0);
    let geaendert = anders(9, |i| {
        let l = i["eintraege"][1]["listen"].as_array_mut().unwrap();
        l.remove(1);
        l[0]["werte"][0]["wert"] = json!("Altes Wohnhaus");
    });
    assert_eq!(weiter(&mut p, &geaendert).fragen, 1);
    let f = p.lesepult_fragen().unwrap().remove(0);
    assert_eq!(f.art, FrageArt::GebaeudeGeloescht);
    assert!(f.ueberschrift.contains("Altes Wohnhaus"));
    assert!(p.lesepult_antworten(f.id, &Antwort::Lesepult).unwrap());
    weiter(&mut p, &geaendert);
    assert_eq!(gebaeude(&p)[0].0, "Altes Wohnhaus");
}

#[test]
fn neue_reihenfolge_gilt_solange_hier_niemand_umsortiert() {
    let gedreht = |n| {
        anders(n, |i| {
            let l = i["eintraege"][1]["personen"].as_array_mut().unwrap();
            l.swap(0, 2);
            l[0]["folge"] = json!(null);
            l[2]["folge"] = json!("danach");
        })
    };
    let namen = |p: &Projekt| -> Vec<String> {
        let f = fund(p, "Brandkataster");
        f.nennungen.iter().map(|n| n.vorname.clone()).collect()
    };
    let (_d, mut p) = projekt();
    erstes(&mut p, &aus(KATASTER));
    weiter(&mut p, &gedreht(5));
    assert_eq!(namen(&p), ["Adam", "Anna", "Johann"]);
    // hier umsortiert: bleibt
    let id = fund(&p, "Brandkataster").id;
    let mut e = p.erfassung_von(id).unwrap().unwrap();
    e.nennungen.swap(0, 1);
    p.fundstelle_speichern(Some(id), &e).unwrap();
    weiter(&mut p, &anders(6, |_| {}));
    assert_eq!(namen(&p), ["Anna", "Adam", "Johann"]);
}

#[test]
fn zwei_scheuern_sind_zwei_gebaeude_und_zwei_werte_eine_neuschaetzung() {
    let (_d, mut p) = projekt();
    let u = anders(1, |i| {
        i["arten"][0]["felder"].as_array_mut().unwrap().push(json!({
            "feld": "f-neu", "name": "Neuer Anschlag", "wo": "l-gebaeude", "form": "betrag",
            "bedeutet": "wert",
        }));
        let l = i["eintraege"][1]["listen"].as_array_mut().unwrap();
        l[0]["werte"][0]["wert"] = json!("Scheune");
        l[1]["werte"].as_array_mut().unwrap().push(
            json!({ "feld": "f-neu", "wert": "80 Rthl.", "geschrieben": "80 Rthl.", "betrag": null }),
        );
    });
    erstes(&mut p, &u);
    let w = wertgeschichte(&p.haus_ansicht("12").unwrap().unwrap());
    let z: Vec<_> = w
        .zeilen
        .iter()
        .map(|z| {
            let s: Vec<_> = z.werte[0]
                .iter()
                .map(|s| (s.wert, s.text.clone()))
                .collect();
            (z.gebaeude.as_str(), s)
        })
        .collect();
    let t = |w, t: &str| (w, Some(t.to_string()));
    assert_eq!(
        z,
        [
            ("Scheune", vec![t(Some(1400), "1.400 fl. 30 kr.")]),
            // Reichstaler sind keine Gulden: nur der Wortlaut
            (
                "Scheune (2.)",
                vec![t(Some(50), "50 fl."), t(None, "80 Rthl.")]
            ),
        ]
    );
}

#[test]
fn eigene_daten_gehen_vor_und_fremde_besitzer_heissen_genannt() {
    let (_d, mut p) = projekt();
    let u = anders(1, |i| {
        let f = i["arten"][0]["felder"].as_array_mut().unwrap();
        f.iter_mut().find(|f| f["feld"] == "f-abgang").unwrap()["bedeutet"] = json!("datum");
        f.push(
            json!({ "feld": "f-seit", "name": "Seit", "wo": "person", "form": "datum",
                       "bedeutet": "datum" }),
        );
        let e = &mut i["eintraege"][1];
        e["personen"][0]["werte"] = json!([{ "feld": "f-seit", "wert": "3.5.1799", "geschrieben": "3.5.1799",
                     "datum": "1799-05-03" }]);
        // zehn Zeichen, aber kein Datum
        e["personen"][1]["werte"] = json!([{ "feld": "f-seit", "wert": "um Martini",
                                             "geschrieben": "um Martini", "datum": null }]);
        e["personen"][2]["rolle_art"] = json!("sonst");
    });
    erstes(&mut p, &u);
    let f = fund(&p, "Brandkataster");
    let d = |i: usize| (f.nennungen[i].datum_text.clone(), f.nennungen[i].jahr);
    assert_eq!(d(0), (Some("3. Mai 1799".into()), Some(1799)));
    assert_eq!(d(1), (Some("um Martini".into()), None));
    assert_eq!(f.nennungen[2].rolle, "Genannt");
    let iso: Vec<Option<String>> = p
        .conn
        .prepare("SELECT datum FROM events WHERE typ = 'Besitzer' ORDER BY id")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(iso, [Some("1799-05-03".into()), None]);
    assert_eq!(gebaeude(&p)[1].3.as_deref(), Some("1810"));
    assert_eq!(folge(&p).len(), 2);
    assert!(weiter(&mut p, &u).geaendert == 0);
}

/// Macht aus den Personen des Brandkataster-Eintrags Bürger.
fn als_buerger(e: &mut Value, bedeutung: &str) {
    for n in e["personen"].as_array_mut().unwrap() {
        n["rolle_art"] = json!(bedeutung);
        n["rolle_name"] = json!("Bürger");
    }
}

#[test]
fn buerger_bleiben_buerger_und_zaehlen_ueberall_mit() {
    let (_d, mut p) = projekt();
    let u = anders(1, |i| als_buerger(&mut i["eintraege"][1], "besitzer"));
    erstes(&mut p, &u);
    let f = fund(&p, "Brandkataster");
    assert!(f.nennungen.iter().all(|n| n.rolle == "Bürger"));
    assert_eq!(folge(&p).len(), 3);
    // „wohnt“ ist dort offen; im Haus stehen sie trotzdem
    let ohne_haus: i64 = p
        .conn
        .query_row(
            "SELECT count(*) FROM events WHERE typ = 'Bürger' AND haus_id IS NULL",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(ohne_haus, 0);
    // jede Person der Besitzerfolge steht auch unter den Personen, mit ihrem Beruf
    let e = export(&p);
    let personen = e["personen"].as_array().unwrap();
    for b in folge(&p) {
        let id = json!(format!("p{}", b.person_ids[0]));
        let x = personen.iter().find(|x| x["id"] == id);
        let x = x.unwrap_or_else(|| panic!("{} fehlt im Export", b.name));
        assert_eq!(x["berufe"], json!(b.berufe));
    }
    assert_eq!(weiter(&mut p, &u).geaendert, 0);
}

/// Eine ältere Fassung hat aus den Bürgern Besitzer gemacht.
#[test]
fn aus_besitzern_werden_beim_naechsten_mal_wieder_buerger() {
    let (_d, mut p) = projekt();
    erstes(&mut p, &aus(KATASTER));
    let b = weiter(
        &mut p,
        &anders(2, |i| als_buerger(&mut i["eintraege"][1], "besitzer")),
    );
    assert_eq!((b.geaendert, b.fragen), (1, 0));
    let f = fund(&p, "Brandkataster");
    assert!(f.nennungen.iter().all(|n| n.rolle == "Bürger"));
}

#[test]
fn buerger_ohne_die_bedeutung_besitz_heissen_genannt() {
    let (_d, mut p) = projekt();
    erstes(
        &mut p,
        &anders(1, |i| als_buerger(&mut i["eintraege"][1], "sonst")),
    );
    // die Gebäude zählen, die Personen nicht
    let f = fund(&p, "Brandkataster");
    assert!(f.zaehlt() && f.nennungen.iter().all(|n| n.rolle == "Genannt"));
    let dort = f.nennungen[0].lesepult.as_ref().unwrap();
    assert_eq!(dort.rolle.as_deref(), Some("Bürger"));
    assert!(folge(&p).is_empty());
}

#[test]
fn rollen_mit_der_bedeutung_besitz_behalten_ihren_namen() {
    let (_d, mut p) = projekt();
    let rollen = ["Eintritt", "Urkunde", "Attest"];
    let mit = |bedeutung: &str| {
        anders(1, |i| {
            let n = i["eintraege"][1]["personen"].as_array_mut().unwrap();
            for (n, r) in n.iter_mut().zip(rollen) {
                n["rolle_art"] = json!(bedeutung);
                n["rolle_name"] = json!(r);
            }
        })
    };
    let hier = |p: &Projekt| -> Vec<String> {
        let f = fund(p, "Brandkataster");
        f.nennungen.into_iter().map(|n| n.rolle).collect()
    };
    erstes(&mut p, &mit("besitzer"));
    assert_eq!(hier(&p), rollen);
    let f = folge(&p);
    assert_eq!(f.len(), 3);
    assert!(f.iter().any(|b| b.ab == Some(1805)));
    let e = export(&p);
    let ids: Vec<&Value> = e["personen"].as_array().unwrap().iter().collect();
    for b in &f {
        let id = json!(format!("p{}", b.person_ids[0]));
        assert!(ids.iter().any(|x| x["id"] == id), "{} fehlt", b.name);
    }
    weiter(&mut p, &mit("sonst"));
    assert_eq!(hier(&p), ["Genannt"; 3]);
    assert!(folge(&p).is_empty());
}

/// Der Brandkataster-Eintrag noch einmal, in Haus 13 und mit eigenen Kennungen.
fn zweiter(i: &Value) -> Value {
    let mut e = i["eintraege"][1].clone();
    e["kennung"] = json!("zweiter-eintrag");
    e["haus"]["nummer"] = json!("13");
    for liste in ["personen", "listen"] {
        for (k, x) in e[liste].as_array_mut().unwrap().iter_mut().enumerate() {
            x["kennung"] = json!(format!("zweiter-{liste}-{k}"));
        }
    }
    e
}

#[test]
fn eintrag_ohne_namen_belegt_das_haus_einer_haeuserliste() {
    let (_d, mut p) = projekt();
    let leer = |art: Option<&str>, vermutet: bool| {
        anders(1, |i| {
            let mut e = zweiter(i);
            e["personen"] = json!([]);
            e["listen"] = json!([]);
            e["haus"]["vermutet"] = json!(vermutet);
            if let Some(a) = art {
                e["art"] = json!(a);
            }
            i["eintraege"].as_array_mut().unwrap().push(e);
        })
    };
    let da = |p: &Projekt| {
        let e = export(p);
        let mut h = e["haeuser"].as_array().unwrap().iter();
        h.any(|h| h["nr"] == "13")
    };
    let u = leer(None, false);
    erstes(&mut p, &u);
    assert!(da(&p));
    // schon mit einer älteren Fassung eingelesen
    p.conn
        .execute(
            "UPDATE lesepult_eintraege SET zaehlt = 0 WHERE kennung = 'zweiter-eintrag'",
            [],
        )
        .unwrap();
    assert!(!da(&p));
    weiter(&mut p, &u);
    assert!(da(&p));
    // ein nur vermutetes Haus und eine Taufe belegen weiter nichts
    weiter(&mut p, &leer(None, true));
    assert!(!da(&p));
    weiter(&mut p, &leer(Some("Taufe"), false));
    assert!(!da(&p));
}

#[test]
fn zwei_haeuser_derselben_haeuserliste_sind_kein_umzug() {
    let (_d, mut p) = projekt();
    let u = anders(1, |i| {
        als_buerger(&mut i["eintraege"][1], "besitzer");
        let e = zweiter(i);
        i["eintraege"].as_array_mut().unwrap().push(e);
    });
    erstes(&mut p, &u);
    let k = p.personen_ueber_haeuser().unwrap();
    assert!(!k.is_empty());
    for h in k.iter().flat_map(|k| &k.hinweise) {
        let arten: Vec<_> = h.einschaetzungen.iter().map(|e| e.art()).collect();
        assert!(
            arten.contains(&"derselben Quelle") && !arten.contains(&"Umzug?"),
            "{arten:?}"
        );
    }
}

#[test]
fn entfernen_laesst_nichts_zurueck() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    let vorher = export(p);
    erstes(p, &aus(KATASTER));
    assert_ne!(export(p), vorher);
    let e = p
        .lesepult_entfernen(&aus(KATASTER).inhalt.herkunft)
        .unwrap();
    assert!(e.geaendert.is_empty(), "{:?}", e.geaendert);
    assert_eq!(export(p), vorher);
    let n: i64 = p
        .conn
        .query_row("SELECT count(*) FROM lesepult_zeilen", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 0);
}

#[test]
fn eigene_liste_ohne_gebaeude_steht_an_der_fundstelle() {
    let mut i = inhalt(vec![eintrag(
        1,
        "a-buerger",
        "1820",
        "114",
        vec![person(1, "sonst", "Georg", "Muster")],
    )]);
    i["arten"] = json!([{ "art": "a-buerger", "name": "Bürgerbuch",
        "felder": [
            { "feld": "f-acker", "name": "Acker", "wo": "l-land", "form": "text", "bedeutet": null },
            { "feld": "f-groesse", "name": "Größe", "wo": "l-land", "form": "text", "bedeutet": null }],
        "listen": [{ "liste": "l-land", "name": "Grundstücke" }] }]);
    i["eintraege"][0]["werte"] = json!([]);
    i["eintraege"][0]["personen"][0]["rolle"] = json!("r-buerger");
    i["eintraege"][0]["personen"][0]["rolle_name"] = json!("Bürger");
    i["eintraege"][0]["listen"] = json!([{ "liste": "l-land", "kennung": "a", "pruefen": [],
        "werte": [{ "feld": "f-acker", "wert": "am Main", "geschrieben": "am Main" },
                  { "feld": "f-groesse", "wert": "2 Morgen", "geschrieben": "2 Morgen" }] }]);
    let d = json!({ "format": "lesepult-aufbereitung/2", "nummer": 1,
        "erzeugt": "2027-01-10T14:05:00", "pruefsumme": pruefsumme(&i), "inhalt": i });
    let (_d, mut p) = projekt();
    erstes(&mut p, &aus(&d.to_string()));
    let h = p.haus_ansicht("114").unwrap().unwrap();
    let f = &h.quellen[0].fundstellen[0];
    let l = f.lesepult.as_ref().unwrap();
    assert_eq!((l.art.as_str(), l.zaehlt), ("Bürgerbuch", false));
    assert_eq!(l.angaben[0].name, "Grundstücke");
    assert_eq!(l.angaben[0].wert, "Acker: am Main, Größe: 2 Morgen");
    // dort hat die Rolle nicht die Bedeutung Besitz
    assert_eq!(f.nennungen[0].rolle, "Genannt");
    let dort = f.nennungen[0].lesepult.as_ref().unwrap();
    assert_eq!(dort.rolle.as_deref(), Some("Bürger"));
    assert!(h.besitzerfolge().is_empty());
}

#[test]
fn datei_mit_schema_8_laesst_sich_weiterfuehren() {
    let (dir, mut p) = projekt();
    let pfad = dir.path().join("a.hausgeschichte");
    erstes(&mut p, &aus(NUR_TAUFE));
    let vorher = fund(&p, "Taufe");
    drop(p);
    // zurück auf den Stand, den eine Fassung mit Schema 8 hinterlässt
    let c = rusqlite::Connection::open(&pfad).unwrap();
    c.execute_batch(
        "DROP TABLE plan_zeichnung_haeuser; DROP TABLE plan_zeichnungen; \
         ALTER TABLE plan_flaechen DROP COLUMN pfad_plan; \
         ALTER TABLE plan_flaechen DROP COLUMN text_plan_x; \
         ALTER TABLE plan_flaechen DROP COLUMN text_plan_y; \
         ALTER TABLE plan_flaechen DROP COLUMN gezeichnet; \
         DROP VIEW zu_pruefen; DROP TABLE ki_aenderungen; \
         ALTER TABLE lesepult_eintraege DROP COLUMN ki_offen; \
         ALTER TABLE lesepult_eintraege DROP COLUMN ki_programm; \
         ALTER TABLE lesepult_eintraege DROP COLUMN inhalt_summe; \
         ALTER TABLE lesepult_eintraege DROP COLUMN geprueft_hier; \
         DROP TABLE ausleihe_gebaeude; ALTER TABLE ausleihen DROP COLUMN alles; \
         DROP TABLE ausleihe_nennungen; CREATE TABLE ausleihe_nennungen (kennung TEXT PRIMARY KEY, \
         herkunft TEXT NOT NULL REFERENCES ausleihen(herkunft) ON DELETE CASCADE, \
         event_id INTEGER REFERENCES events(id) ON DELETE SET NULL, vorname TEXT NOT NULL, \
         nachname TEXT NOT NULL, beruf TEXT NOT NULL); \
         INSERT INTO ausleihen (herkunft, titel, ausgegeben) VALUES ('h', 'Buch', 'x'); \
         INSERT INTO ausleihe_nennungen VALUES ('k', 'h', 1, 'Eva', 'Muster', ''); \
         DROP VIEW lesepult_ereignisse_daneben; DROP VIEW lesepult_fundstellen_daneben; \
         DROP TABLE lesepult_zeilen; ALTER TABLE lesepult_eintraege DROP COLUMN zaehlt; \
         ALTER TABLE lesepult_nennungen DROP COLUMN platz; PRAGMA user_version = 8;",
    )
    .unwrap();
    drop(c);
    let mut p = Projekt::oeffnen(&pfad).unwrap();
    assert_eq!(fund(&p, "Taufe"), vorher);
    let ausgeliehen: (String, bool) = p
        .conn
        .query_row(
            "SELECT n.stand, a.alles FROM ausleihe_nennungen n JOIN ausleihen a USING (herkunft)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(
        ausgeliehen,
        (r#"{"vorname":"Eva","nachname":"Muster"}"#.into(), false)
    );
    let plaetze: Vec<i64> = p
        .conn
        .prepare("SELECT platz FROM lesepult_nennungen ORDER BY rowid")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(plaetze, [0, 1]);
    assert_eq!(weiter(&mut p, &aus(KATASTER)).neu, 1);
    assert_eq!(fund(&p, "Taufe"), vorher);
    assert_eq!(folge(&p).len(), 3);
}
