use std::path::Path;

use serde_json::{Value, json};

use super::abgleich::datum_lesbar;
use super::datei::{lesen_aus, pruefsumme};
use super::*;
use crate::ansicht::tests::beispiel;
use crate::ueber_haeuser::tests::person_ids;
use crate::{ErfassteNennung, Erfassung, Projekt, als_json};

/// Das Beispiel aus der Formatbeschreibung des Lesepults, unverändert.
const BEISPIEL: &str = include_str!("../../tests/daten/lesepult-beispiel.aufbereitung.json");

const H: &str = "3f2a91c04d5e4b7f8a6c1d2e3f405162";

fn k(n: u32) -> String {
    format!("{n:032x}")
}

/// Baut eine gültige Datei aus dem Inhalt.
pub(crate) fn datei(nummer: i64, inhalt: &Value) -> Uebergabe {
    let text = json!({
        "format": "lesepult-aufbereitung/1", "nummer": nummer, "erzeugt": "2027-01-10T14:05:00",
        "pruefsumme": pruefsumme(inhalt), "inhalt": inhalt,
    });
    lesen_aus(text.to_string().as_bytes(), "x".into()).unwrap()
}

pub(crate) fn person(n: u32, rolle_art: &str, vorname: &str, name: &str) -> Value {
    json!({
        "kennung": k(n), "rolle": rolle_art, "rolle_art": rolle_art,
        "vorname": vorname, "name": name, "geschrieben": format!("{vorname} {name}").trim(),
        "beruf": null, "stand": null, "herkunftsort": null, "wohnt": "ja",
        "vater": null, "mutter": null, "erschlossen": [], "namenshilfe": false, "pruefen": [],
    })
}

pub(crate) fn eintrag(n: u32, art: &str, datum: &str, haus: &str, personen: Vec<Value>) -> Value {
    json!({
        "kennung": k(1000 + n), "band": "V", "seite": format!("SAM_{n}"), "zeilen": [4, 5],
        "art": art, "datum": datum,
        "haus": { "nummer": haus, "vermutet": false, "grund": null, "zaehlung": "Hausnummern",
                  "zaehlung_vermutet": false },
        "pruefen": [], "ungeklaert": [], "personen": personen,
    })
}

pub(crate) fn inhalt(eintraege: Vec<Value>) -> Value {
    json!({
        "herkunft": H, "ziel": null, "titel": "Musterdorf, Kirchenbücher", "umfang": null,
        "nicht_gelesen": [],
        "zaehlungen": [{ "name": "Hausnummern", "von": 1796, "bis": null }],
        "baende": [{ "band": "V", "von": 1808, "bis": 1811 }],
        "eintraege": eintraege, "ehepaare": [], "menschen": [], "verschieden": [],
    })
}

fn erstes(p: &mut Projekt, i: &Value) -> Bericht {
    let u = datei(1, i);
    let z = p.lesepult_vorschau(&u).unwrap().zuordnung();
    p.lesepult_uebernehmen(&u, Some(&z)).unwrap()
}

fn weiter(p: &mut Projekt, nummer: i64, i: &Value) -> Bericht {
    p.lesepult_uebernehmen(&datei(nummer, i), None).unwrap()
}

/// Taufe von Eva in Haus 114, Vater Michael (Müller), Pate Hans, der dort nicht wohnt.
fn taufe() -> Value {
    let mut eva = person(1, "hauptperson", "Eva", "Beispiel");
    eva["vater"] = json!(k(2));
    let mut vater = person(2, "vater", "Michael", "Beispiel");
    vater["beruf"] = json!("Müller");
    let mut pate = person(3, "pate", "Hans", "Nachbar");
    pate["wohnt"] = json!("nein");
    eintrag(1, "Taufe", "1808-03-01", "114", vec![eva, vater, pate])
}

/// Alles, was in der Datei steht, bis auf Zeitangaben des Einlesens.
fn alles(p: &Projekt) -> Vec<String> {
    let mut aus = Vec::new();
    for (tabelle, spalten) in [
        ("sources", "titel, von, bis, zaehlung_id"),
        ("houses", "zaehlung_id, hausnummer"),
        (
            "citations",
            "id, haus_id IS NULL, angabe, status, pruefgrund, bemerkung, zeilen_von",
        ),
        ("persons", "id, vorname, nachname, vater_id, mutter_id"),
        (
            "events",
            "id, person_id, haus_id IS NULL, typ, jahr, datum, datum_text, name_original, beruf",
        ),
        ("personen_verschieden", "a, b"),
        ("ehepaare", "a, b"),
        ("zaehlungen", "name"),
        ("lesepult_eintraege", "kennung, citation_id, stand"),
        ("lesepult_nennungen", "kennung, event_id, wohnt, stand"),
        ("lesepult_fragen", "art, gegenstand, inhalt, status"),
    ] {
        let mut stmt = p
            .conn
            .prepare(&format!(
                "SELECT json_array({spalten}) FROM {tabelle} ORDER BY 1"
            ))
            .unwrap();
        let zeilen: Vec<String> = stmt
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        aus.extend(zeilen.into_iter().map(|z| format!("{tabelle} {z}")));
    }
    aus
}

/// Was ohne das Lesepult in der Datei steht.
fn ohne_lesepult(p: &Projekt) -> Vec<String> {
    alles(p)
        .into_iter()
        .filter(|z| !z.starts_with("lesepult_"))
        .collect()
}

fn fundstelle(p: &Projekt, n: u32) -> i64 {
    p.conn
        .query_row(
            "SELECT citation_id FROM lesepult_eintraege WHERE kennung = ?1",
            [k(1000 + n)],
            |r| r.get(0),
        )
        .unwrap()
}

fn nennung_person(p: &Projekt, n: u32) -> i64 {
    p.conn
        .query_row(
            "SELECT e.person_id FROM lesepult_nennungen n JOIN events e ON e.id = n.event_id \
             WHERE n.kennung = ?1",
            [k(n)],
            |r| r.get(0),
        )
        .unwrap()
}

fn lesbar_ab(p: &Projekt) -> i64 {
    p.conn
        .query_row("SELECT lesbar_ab FROM projekt_angaben", [], |r| r.get(0))
        .unwrap()
}

fn mensch(nennungen: &[u32], bestaetigt: bool) -> Value {
    json!({ "nennungen": nennungen.iter().map(|n| k(*n)).collect::<Vec<_>>(),
            "bestaetigt": bestaetigt, "person": null, "nicht": [] })
}

fn verweis(p: &Projekt, id: i64, name: &str) -> Value {
    json!({ "kennung": p.kennung_der_person(id).unwrap(), "name": name })
}

fn maske(p: &Projekt, n: u32) -> (i64, Erfassung) {
    let f = fundstelle(p, n);
    (f, p.erfassung_von(f).unwrap().unwrap())
}

// ---- Datei

#[test]
fn beispiel_aus_dem_format_laesst_sich_einlesen() {
    let u = lesen_aus(BEISPIEL.as_bytes(), "b".into()).unwrap();
    assert_eq!(
        u.pruefsumme,
        "b0615a3ee2eb44ab90905ec0c4aca021dc9bd576e45debce4b81a06aecfc0ce8"
    );
    let dir = tempfile::tempdir().unwrap();
    let mut p = Projekt::neu(&dir.path().join("Musterdorf.hausgeschichte")).unwrap();
    let v = p.lesepult_vorschau(&u).unwrap();
    assert_eq!(
        (v.eintraege, v.nennungen, v.haus_vermutet, v.offen),
        (2, 3, 1, 1)
    );
    assert_eq!(v.zaehlungen[0].vorschlag, None);
    let b = p.lesepult_uebernehmen(&u, Some(&v.zuordnung())).unwrap();
    // die zugeordnete Person gibt es in dieser Projektdatei nicht
    assert_eq!((b.neu, b.fragen), (2, 1));
    assert_eq!(p.lesepult_fragen().unwrap()[0].art, FrageArt::Person);
    let f = p
        .fundstelle(p.fundstellen_der_quelle(1, false).unwrap()[0].id)
        .unwrap()
        .unwrap();
    assert_eq!(f.angabe, "SAM_9001, Z. 4–5");
    assert_eq!(f.haus.as_deref(), Some("114"));
    assert_eq!(f.nennungen[0].rolle, "Taufe");
    assert_eq!(f.nennungen[0].datum_text.as_deref(), Some("1. März 1808"));
    assert_eq!(f.lesepult.unwrap().art, "Taufe");
    let z = p.zaehlungen().unwrap();
    assert!(z.iter().any(|z| z.name == "Zählung 1796"));
    assert_eq!(lesbar_ab(&p), 8);
}

#[test]
fn beschaedigte_und_fremde_dateien() {
    let halb = &BEISPIEL.as_bytes()[..BEISPIEL.len() / 2];
    let art = |t: &[u8]| lesen_aus(t, "b".into()).unwrap_err();
    assert!(matches!(art(halb), Lesefehler::Unvollstaendig(_)));
    let anders = BEISPIEL.replace("Müller", "Muller");
    assert!(matches!(
        art(anders.as_bytes()),
        Lesefehler::Unvollstaendig(_)
    ));
    let neuer = BEISPIEL.replace("aufbereitung/1", "aufbereitung/3");
    assert!(matches!(art(neuer.as_bytes()), Lesefehler::Format(..)));
    // unbekannte Felder werden überlesen
    let mut v: Value = serde_json::from_str(BEISPIEL).unwrap();
    v["inhalt"]["neu"] = json!({ "b": 1, "a": ["ä\u{1f}/\"\\\n"] });
    v["pruefsumme"] = json!(pruefsumme(&v["inhalt"]));
    assert!(lesen_aus(v.to_string().as_bytes(), "b".into()).is_ok());
}

#[test]
fn nur_eigene_dateinamen() {
    let p = Path::new("/x/Dorf.hausgeschichte");
    assert!(gehoert_zu("Dorf.3f2a91c0.aufbereitung.json", p));
    for n in [
        "~Dorf.3f2a91c0.aufbereitung.json",
        "Dorf2.3f2a91c0.aufbereitung.json",
        "Dorf.aufbereitung.json",
        "Dorf.3f2a91c.aufbereitung.json",
        "Dorf.vor-lesepult-1.3f2a91c0.aufbereitung.json",
        "Dorf.3f2a91c0.aufbereitung (Konflikt).json",
    ] {
        assert!(!gehoert_zu(n, p), "{n}");
    }
}

#[test]
fn datum_fuer_menschen() {
    assert_eq!(datum_lesbar("1808-03-01"), "1. März 1808");
    assert_eq!(datum_lesbar("1811-06"), "Juni 1811");
    assert_eq!(datum_lesbar("1811"), "1811");
}

// ---- Übernehmen

#[test]
fn besitzerfolge_export_und_prueflisten_bleiben_gleich() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    // Georg Weber steht in Haus 102; das Lesepult nennt dort Leute gleichen Namens
    let mut weber = person(10, "hauptperson", "Georg", "Weber");
    weber["pruefen"] = json!([{ "feld": "vorname", "grund": "unsicher gelesen" }]);
    weber["beruf"] = json!("Schmied");
    let vor = |p: &Projekt| {
        let mut e = p.exportieren("x").unwrap();
        e.erzeugt = String::new();
        let folgen: Vec<_> = p
            .haeuser_kurz()
            .unwrap()
            .iter()
            .filter(|h| h.nr != "114")
            .map(|h| p.haus_ansicht(&h.nr).unwrap().unwrap().besitzerfolge())
            .collect();
        (
            als_json(&e),
            folgen,
            p.pruef_ids(None).unwrap(),
            p.pruefgruppen(None).unwrap(),
            p.pruefliste().unwrap(),
        )
    };
    let vorher = vor(p);
    let weber_vorher = person_ids(p, "Weber");
    erstes(
        p,
        &inhalt(vec![taufe(), eintrag(2, "Tod", "1811", "102", vec![weber])]),
    );
    assert_eq!(vor(p), vorher);
    // gleicher Name im selben Haus: eigene Person
    assert_eq!(person_ids(p, "Weber").len(), weber_vorher.len() + 1);
    let f = p.fundstelle(fundstelle(p, 2)).unwrap().unwrap();
    assert!(f.status_pruefen);
    assert_eq!(
        f.pruefgruende,
        ["Lesepult: Vorname („Georg Weber“): unsicher gelesen"]
    );
    assert!(p.als_geprueft(f.id).is_err(), "nur im Lesepult zu klären");
    p.regeln_anwenden().unwrap();
    assert_eq!(vor(p).2, vorher.2);
}

#[test]
fn nur_bewohner_stehen_im_haus() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    erstes(p, &inhalt(vec![taufe()]));
    let haus = |n: u32| -> Option<i64> {
        p.conn
            .query_row(
                "SELECT e.haus_id FROM lesepult_nennungen n JOIN events e ON e.id = n.event_id \
                 WHERE n.kennung = ?1",
                [k(n)],
                |r| r.get(0),
            )
            .unwrap()
    };
    assert!(haus(1).is_some() && haus(2).is_some());
    assert_eq!(haus(3), None, "Pate wohnt nicht dort");
    // Vater ist eingetragen
    let v: Option<i64> = p
        .conn
        .query_row(
            "SELECT vater_id FROM persons WHERE id = ?1",
            [nennung_person(p, 1)],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(v, Some(nennung_person(p, 2)));
}

#[test]
fn dieselbe_datei_noch_einmal_aendert_nichts() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    let i = inhalt(vec![taufe()]);
    erstes(p, &i);
    assert_eq!(p.lesepult_lage(&datei(1, &i)).unwrap(), Lage::Unveraendert);
    let vorher = alles(p);
    let ber = weiter(p, 1, &i);
    assert_eq!((ber.neu, ber.geaendert, ber.fragen), (0, 0, 0));
    assert_eq!(alles(p), vorher);
}

#[test]
fn lage_der_datei() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    let mut i = inhalt(vec![taufe()]);
    assert_eq!(
        p.lesepult_lage(&datei(1, &i)).unwrap(),
        Lage::Neu { ziel_passt: false }
    );
    i["ziel"] = json!("ffffffffffffffffffffffffffffffff");
    assert_eq!(p.lesepult_lage(&datei(1, &i)).unwrap(), Lage::AnderesZiel);
    i["ziel"] = json!(p.projekt_kennung().unwrap());
    assert_eq!(
        p.lesepult_lage(&datei(1, &i)).unwrap(),
        Lage::Neu { ziel_passt: true }
    );
    assert!(p.lesepult_uebernehmen(&datei(1, &i), None).is_err());
    erstes(p, &i);
    let mut j = i.clone();
    j["titel"] = json!("Anders");
    assert_eq!(
        p.lesepult_lage(&datei(2, &j)).unwrap(),
        Lage::Uebernehmen { automatisch: true }
    );
    assert_eq!(p.lesepult_lage(&datei(1, &j)).unwrap(), Lage::NichtNeuer);
    p.lesepult_uebergehen(&datei(1, &j)).unwrap();
    assert_eq!(p.lesepult_lage(&datei(1, &j)).unwrap(), Lage::Unveraendert);
    p.lesepult_automatisch(H, false).unwrap();
    assert_eq!(
        p.lesepult_lage(&datei(2, &i)).unwrap(),
        Lage::Uebernehmen { automatisch: false }
    );
}

#[test]
fn nur_im_lesepult_geaendert_wird_uebernommen() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    let mut i = inhalt(vec![taufe()]);
    erstes(p, &i);
    let f = fundstelle(p, 1);
    i["eintraege"][0]["haus"]["nummer"] = json!("115");
    i["eintraege"][0]["datum"] = json!("1808-03-02");
    i["eintraege"][0]["zeilen"] = json!([6]);
    i["eintraege"][0]["personen"][1]["beruf"] = json!("Bäcker");
    i["eintraege"][0]["personen"][1]["name"] = json!("Beispil");
    i["eintraege"].as_array_mut().unwrap().push(eintrag(
        2,
        "Tod",
        "1810",
        "114",
        vec![person(20, "hauptperson", "Eva", "Neu")],
    ));
    let ber = weiter(p, 2, &i);
    assert_eq!((ber.neu, ber.geaendert, ber.fragen), (1, 1, 0));
    assert_eq!(fundstelle(p, 1), f, "dieselbe Fundstelle");
    let d = p.fundstelle(f).unwrap().unwrap();
    assert_eq!(d.haus.as_deref(), Some("115"));
    assert_eq!(d.angabe, "SAM_1, Z. 6");
    assert_eq!(d.nennungen[1].beruf.as_deref(), Some("Bäcker"));
    assert_eq!(d.nennungen[1].name(), "Michael Beispil");
    assert_eq!(d.nennungen[0].datum_text.as_deref(), Some("2. März 1808"));
}

#[test]
fn hier_geaendertes_bleibt_und_beidseitiges_wird_gefragt() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    let mut i = inhalt(vec![taufe()]);
    erstes(p, &i);
    let (f, mut e) = maske(p, 1);
    e.haus = "116".into();
    e.nennungen[1].beruf = "Wirt".into();
    e.nennungen[0].jahr = Some(1809);
    p.fundstelle_speichern(Some(f), &e).unwrap();
    // im Lesepult ändert sich etwas anderes: alles hier bleibt
    i["eintraege"][0]["zeilen"] = json!([9]);
    let ber = weiter(p, 2, &i);
    assert_eq!(ber.fragen, 0);
    let d = p.fundstelle(f).unwrap().unwrap();
    assert_eq!(d.angabe, "SAM_1, Z. 9");
    assert_eq!(d.haus.as_deref(), Some("116"));
    assert_eq!(d.nennungen[1].beruf.as_deref(), Some("Wirt"));
    assert_eq!(d.nennungen[0].jahr, Some(1809));
    // jetzt auch dort: fragen, bis dahin bleibt es
    i["eintraege"][0]["haus"]["nummer"] = json!("117");
    i["eintraege"][0]["personen"][1]["beruf"] = json!("Bäcker");
    assert_eq!(weiter(p, 3, &i).fragen, 2);
    assert_eq!(
        p.fundstelle(f).unwrap().unwrap().haus.as_deref(),
        Some("116")
    );
    // unverändert noch einmal: dieselben zwei Fragen, nicht mehr
    assert_eq!(weiter(p, 3, &i).fragen, 2);
    let fragen = p.lesepult_fragen().unwrap();
    let von = |feld: &str| {
        fragen
            .iter()
            .find(|f| f.ueberschrift.starts_with(feld))
            .unwrap()
    };
    assert_eq!(
        von("Haus").staende,
        [
            ("Bisher".to_string(), "Haus 114 (Hausnummern)".to_string()),
            ("Hier".into(), "Haus 116 (Hausnummern)".into()),
            ("Lesepult".into(), "Haus 117 (Hausnummern)".into()),
        ]
    );
    p.lesepult_antworten(von("Haus").id, &Antwort::Lesepult)
        .unwrap();
    p.lesepult_antworten(von("Beruf").id, &Antwort::Hier)
        .unwrap();
    let d = p.fundstelle(f).unwrap().unwrap();
    assert_eq!(d.haus.as_deref(), Some("117"));
    assert_eq!(d.nennungen[1].beruf.as_deref(), Some("Wirt"));
    // die Antwort gilt, bis sich die Angabe dort wieder ändert
    i["eintraege"][0]["zeilen"] = json!([10]);
    assert_eq!(weiter(p, 4, &i).fragen, 0);
    i["eintraege"][0]["personen"][1]["beruf"] = json!("Schmied");
    assert_eq!(weiter(p, 5, &i).fragen, 1);
}

#[test]
fn eigene_bezeichnung_der_fundstelle_bleibt_ohne_frage() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    let mut i = inhalt(vec![taufe()]);
    erstes(p, &i);
    let (f, mut e) = maske(p, 1);
    e.angabe = "Nr. 12".into();
    p.fundstelle_speichern(Some(f), &e).unwrap();
    // im Lesepult kommt darüber eine Zeile dazu, dann noch eine
    for (nummer, zeile) in [(2, 9), (3, 10)] {
        i["eintraege"][0]["zeilen"] = json!([zeile]);
        assert_eq!(weiter(p, nummer, &i).fragen, 0);
        assert_eq!(p.fundstelle(f).unwrap().unwrap().angabe, "Nr. 12");
    }
}

#[test]
fn entfallenes_wird_gefragt() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    let zweiter = eintrag(
        2,
        "Tod",
        "1810",
        "114",
        vec![person(20, "hauptperson", "Eva", "Alt")],
    );
    let voll = inhalt(vec![taufe(), zweiter.clone()]);
    erstes(p, &voll);
    let mut i = voll.clone();
    i["eintraege"].as_array_mut().unwrap().remove(1);
    i["eintraege"][0]["personen"]
        .as_array_mut()
        .unwrap()
        .remove(2);
    let vorher = ohne_lesepult(p);
    assert_eq!(weiter(p, 2, &i).fragen, 2);
    assert_eq!(
        ohne_lesepult(p),
        vorher,
        "bis zur Antwort bleibt alles stehen"
    );
    let fragen = p.lesepult_fragen().unwrap();
    let von = |a: FrageArt| fragen.iter().find(|f| f.art == a).unwrap().id;
    p.lesepult_antworten(von(FrageArt::EintragEntfallen), &Antwort::Lesepult)
        .unwrap();
    p.lesepult_antworten(von(FrageArt::NennungEntfallen), &Antwort::Hier)
        .unwrap();
    assert!(person_ids(p, "Alt").is_empty());
    assert_eq!(person_ids(p, "Nachbar").len(), 1, "hier behalten");
    i["eintraege"][0]["zeilen"] = json!([12]);
    assert_eq!(weiter(p, 3, &i).fragen, 0, "nicht noch einmal fragen");
}

#[test]
fn nicht_gelesen_und_ungeklaert_ist_nicht_entfallen() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    let voll = inhalt(vec![taufe(), eintrag(2, "Tod", "1810", "114", vec![])]);
    erstes(p, &voll);
    let mut i = voll.clone();
    i["eintraege"].as_array_mut().unwrap().remove(1);
    i["nicht_gelesen"] = json!([{ "band": "V", "seite": "SAM_2" }]);
    assert_eq!(weiter(p, 2, &i).fragen, 0, "Seite nicht gelesen");
    i["eintraege"] = json!([]);
    i["nicht_gelesen"] = json!([{ "band": "V", "seite": null }]);
    assert_eq!(weiter(p, 3, &i).fragen, 0, "Band nicht gelesen");
    i["nicht_gelesen"] = json!([]);
    i["umfang"] = json!(["VI"]);
    assert_eq!(weiter(p, 4, &i).fragen, 0, "Band nicht im Umfang");
    let mut u = voll.clone();
    u["eintraege"][0]["personen"]
        .as_array_mut()
        .unwrap()
        .remove(2);
    u["eintraege"][0]["ungeklaert"] = json!([k(3)]);
    assert_eq!(weiter(p, 5, &u).fragen, 0, "Nennung ungeklärt");
    assert_eq!(person_ids(p, "Nachbar").len(), 1);
}

#[test]
fn hier_geloeschtes_kommt_nicht_wieder() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    let mut i = inhalt(vec![taufe(), eintrag(2, "Tod", "1810", "114", vec![])]);
    erstes(p, &i);
    p.fundstelle_loeschen(fundstelle(p, 1)).unwrap();
    i["eintraege"][1]["zeilen"] = json!([7]);
    let ber = weiter(p, 2, &i);
    assert_eq!((ber.neu, ber.fragen), (0, 0));
    assert!(person_ids(p, "Beispiel").is_empty());
    i["eintraege"][0]["datum"] = json!("1808-03-05");
    assert_eq!(weiter(p, 3, &i).fragen, 1);
    let f = p.lesepult_fragen().unwrap()[0].clone();
    assert_eq!(f.art, FrageArt::EintragGeloescht);
    assert!(!p.lesepult_antworten(f.id, &Antwort::Hier).unwrap());
    i["eintraege"][1]["zeilen"] = json!([8]);
    assert_eq!(weiter(p, 4, &i).fragen, 0, "gilt bis zur nächsten Änderung");
    i["eintraege"][0]["datum"] = json!("1808-03-06");
    assert_eq!(weiter(p, 5, &i).fragen, 1);
    let f = p.lesepult_fragen().unwrap()[0].id;
    assert!(p.lesepult_antworten(f, &Antwort::Lesepult).unwrap());
    // dieselbe Datei darf noch einmal kommen
    assert_eq!(
        p.lesepult_lage(&datei(5, &i)).unwrap(),
        Lage::Uebernehmen { automatisch: false }
    );
    assert_eq!(weiter(p, 5, &i).neu, 1);
    assert_eq!(person_ids(p, "Beispiel").len(), 2);
}

#[test]
fn einzelne_nennung_hier_geloescht() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    let mut i = inhalt(vec![taufe()]);
    erstes(p, &i);
    let (f, mut e) = maske(p, 1);
    e.nennungen.remove(2);
    p.fundstelle_speichern(Some(f), &e).unwrap();
    i["eintraege"][0]["zeilen"] = json!([7]);
    assert_eq!(weiter(p, 2, &i).fragen, 0);
    assert!(person_ids(p, "Nachbar").is_empty());
    i["eintraege"][0]["personen"][2]["beruf"] = json!("Wirt");
    assert_eq!(weiter(p, 3, &i).fragen, 1);
    let frage = p.lesepult_fragen().unwrap()[0].id;
    p.lesepult_antworten(frage, &Antwort::Hier).unwrap();
    i["eintraege"][0]["zeilen"] = json!([8]);
    assert_eq!(weiter(p, 4, &i).fragen, 0);
}

// ---- Zählungen und Bände

fn zwei_zaehlungen(p: &mut Projekt) -> (i64, i64) {
    (
        p.zaehlung_anlegen("Zählung 1796", Some(1796), Some(1817))
            .unwrap(),
        p.zaehlung_anlegen("Zählung 1817", Some(1817), None)
            .unwrap(),
    )
}

#[test]
fn band_ueber_den_wechsel_der_zaehlung() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    let (z96, z17) = zwei_zaehlungen(p);
    let mut kind = person(5, "hauptperson", "", "");
    kind["vorname"] = json!(null);
    kind["name"] = json!(null);
    kind["geschrieben"] = json!(null);
    let mut a = eintrag(1, "Taufe", "1810", "114", vec![kind]);
    let mut c = eintrag(
        2,
        "Taufe",
        "1818",
        "114",
        vec![person(6, "hauptperson", "Eva", "X")],
    );
    a["haus"]["zaehlung"] = json!("Zählung 1796");
    c["haus"]["zaehlung"] = json!("Zählung 1817");
    let gleich = |p: &Projekt| {
        let mut e = p.exportieren("x").unwrap();
        e.erzeugt = String::new();
        als_json(&e)
    };
    let vorher = gleich(p);
    erstes(p, &inhalt(vec![a, c]));
    // Zählungen, die nur das Lesepult belegt, kommen nicht in den Export
    assert_eq!(gleich(p), vorher);
    let zaehlung = |p: &Projekt, n: u32| -> i64 {
        p.conn
            .query_row(
                "SELECT h.zaehlung_id FROM citations c JOIN houses h ON h.id = c.haus_id WHERE c.id = ?1",
                [fundstelle(p, n)],
                |r| r.get(0),
            )
            .unwrap()
    };
    assert_eq!((zaehlung(p, 1), zaehlung(p, 2)), (z96, z17));
    for n in [1, 2] {
        // Speichern in der Maske verschiebt nichts, auch ein Kind ohne Namen bleibt
        let (f, e) = maske(p, n);
        p.fundstelle_speichern(Some(f), &e).unwrap();
        assert_eq!(p.fundstelle(f).unwrap().unwrap().nennungen.len(), 1);
    }
    assert_eq!((zaehlung(p, 1), zaehlung(p, 2)), (z96, z17));
    let quelle = p
        .quellen_info()
        .unwrap()
        .into_iter()
        .find(|q| q.aus_lesepult)
        .unwrap();
    assert!(p.quelle_verschieben(quelle.id, z17).is_err());
}

#[test]
fn neue_zaehlung_wird_gefragt() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    let mut i = inhalt(vec![taufe()]);
    erstes(p, &i);
    let mut neu = eintrag(
        2,
        "Tod",
        "1820",
        "7",
        vec![person(20, "hauptperson", "Eva", "Neu")],
    );
    neu["haus"]["zaehlung"] = json!("Zählung 1817");
    i["eintraege"].as_array_mut().unwrap().push(neu);
    let ber = weiter(p, 2, &i);
    assert_eq!((ber.neu, ber.fragen), (0, 1));
    let f = p.lesepult_fragen().unwrap()[0].clone();
    assert_eq!(f.art, FrageArt::Zaehlung);
    assert!(
        p.lesepult_antworten(f.id, &Antwort::Zaehlung(None))
            .unwrap()
    );
    assert_eq!(weiter(p, 2, &i).neu, 1);
}

#[test]
fn haus_ohne_zaehlung_steht_im_vermerk() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    let mut e = taufe();
    e["haus"]["zaehlung"] = json!(null);
    erstes(p, &inhalt(vec![e]));
    let d = p.fundstelle(fundstelle(p, 1)).unwrap().unwrap();
    assert_eq!(d.haus, None);
    assert_eq!(d.bemerkung.as_deref(), Some("Haus 114, Zählung offen"));
}

#[test]
fn umbenannter_und_geteilter_band() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    let mut i = inhalt(vec![taufe(), eintrag(2, "Tod", "1810", "114", vec![])]);
    erstes(p, &i);
    let quelle = |p: &Projekt, n: u32| p.fundstelle(fundstelle(p, n)).unwrap().unwrap().quelle_id;
    let q = quelle(p, 1);
    let quellen = p.quellen_info().unwrap().len();
    // umbenannt: dieselbe Quelle
    i["baende"][0]["band"] = json!("Band 5");
    for n in 0..2 {
        i["eintraege"][n]["band"] = json!("Band 5");
    }
    assert_eq!(weiter(p, 2, &i).fragen, 0);
    assert_eq!(quelle(p, 1), q);
    assert_eq!(p.quellen_info().unwrap().len(), quellen);
    // geteilt: fragen, bis dahin bleibt der Eintrag, wo er ist
    i["baende"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "band": "Band 5b", "von": 1810, "bis": 1810 }));
    i["eintraege"][1]["band"] = json!("Band 5b");
    assert_eq!(weiter(p, 3, &i).fragen, 1);
    assert_eq!(quelle(p, 2), q);
    let f = p.lesepult_fragen().unwrap()[0].clone();
    assert_eq!(f.art, FrageArt::Band);
    assert!(p.lesepult_antworten(f.id, &Antwort::Quelle(None)).unwrap());
    weiter(p, 3, &i);
    assert_ne!(quelle(p, 2), q);
    assert_eq!(quelle(p, 1), q);
}

// ---- Personen

#[test]
fn zusammengefasste_werden_eine_person() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    let mut i = inhalt(vec![
        taufe(),
        eintrag(
            2,
            "Tod",
            "1811",
            "114",
            vec![person(20, "hauptperson", "M.", "Beispiel")],
        ),
        eintrag(
            3,
            "Taufe",
            "1812",
            "114",
            vec![person(30, "vater", "Michael", "Beispiel")],
        ),
    ]);
    i["eintraege"][1]["personen"][0]["pruefen"] =
        json!([{ "feld": "vorname", "grund": "Abkürzung" }]);
    i["menschen"] = json!([mensch(&[2, 20], true)]);
    erstes(p, &i);
    let vater = nennung_person(p, 2);
    assert_eq!(nennung_person(p, 20), vater);
    assert_ne!(
        nennung_person(p, 30),
        vater,
        "nicht aufgeführt: steht für sich"
    );
    // Die Gruppe wird im Lesepult gelöst und anders gebildet: Hier gilt, was hier steht
    i["menschen"] = json!([mensch(&[20, 30], true)]);
    assert_eq!(weiter(p, 2, &i).fragen, 0);
    assert_eq!(nennung_person(p, 20), vater);
    assert_ne!(nennung_person(p, 30), vater);
    // eine neue Nennung kommt zur Person ihrer Gruppe
    i["eintraege"].as_array_mut().unwrap().push(eintrag(
        4,
        "Taufe",
        "1809",
        "114",
        vec![person(40, "vater", "Michael", "Beispiel")],
    ));
    i["menschen"] = json!([mensch(&[2, 40], false)]);
    weiter(p, 3, &i);
    assert_eq!(nennung_person(p, 40), vater);
    let d = p.fundstelle(fundstelle(p, 4)).unwrap().unwrap();
    assert!(d.nennungen[0].lesepult.as_ref().unwrap().nach_regel);
}

#[test]
fn zuordnung_zu_vorhandener_person() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    let rein = person_ids(p, "Rein")[0];
    let mut i = inhalt(vec![
        eintrag(
            1,
            "Tod",
            "1811",
            "101",
            vec![person(1, "hauptperson", "Adam", "Rein")],
        ),
        eintrag(
            2,
            "Tod",
            "1812",
            "101",
            vec![person(2, "vater", "Adam", "Rein")],
        ),
    ]);
    // die zweite Nennung haben nur Regeln dazugestellt: nie zur Person aus anderer Quelle
    let mut m = mensch(&[1, 2], true);
    m["nur_regeln"] = json!([k(2)]);
    m["person"] = verweis(p, rein, "Adam Rein");
    i["menschen"] = json!([m]);
    let name = |p: &Projekt| p.person_ansicht(rein).unwrap().unwrap().name;
    let vorher = name(p);
    assert_eq!(erstes(p, &i).fragen, 0);
    assert_eq!(nennung_person(p, 1), rein);
    assert_ne!(nennung_person(p, 2), rein);
    assert_eq!(name(p), vorher);
}

#[test]
fn unklare_zuordnung_wird_gefragt() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    let rein = person_ids(p, "Rein")[0];
    let mut i = inhalt(vec![eintrag(
        1,
        "Tod",
        "1811",
        "101",
        vec![person(1, "hauptperson", "Adam", "Rein")],
    )]);
    let mut m = mensch(&[1], true);
    m["person"] = verweis(p, rein, "Kilian Anders");
    i["menschen"] = json!([m]);
    assert_eq!(erstes(p, &i).fragen, 1);
    assert_ne!(nennung_person(p, 1), rein);
    let f = p.lesepult_fragen().unwrap()[0].clone();
    assert_eq!(f.antworten[1].0, Antwort::Person(rein));
    p.lesepult_antworten(f.id, &Antwort::Person(rein)).unwrap();
    assert_eq!(nennung_person(p, 1), rein);
    i["eintraege"][0]["zeilen"] = json!([8]);
    assert_eq!(weiter(p, 2, &i).fragen, 0);
    assert_eq!(nennung_person(p, 1), rein);
}

#[test]
fn verschieden_und_ist_es_nicht_gelten_hier() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    let rein = person_ids(p, "Rein")[0];
    let mut i = inhalt(vec![
        eintrag(
            1,
            "Tod",
            "1811",
            "101",
            vec![person(1, "hauptperson", "Adam", "Rein")],
        ),
        eintrag(
            2,
            "Tod",
            "1812",
            "101",
            vec![person(2, "hauptperson", "Adam", "Rein")],
        ),
    ]);
    let mut m = mensch(&[1], true);
    m["nicht"] = json!([verweis(p, rein, "Adam Rein")]);
    i["menschen"] = json!([m]);
    i["verschieden"] = json!([[k(1), k(2)]]);
    erstes(p, &i);
    let (x, y) = (nennung_person(p, 1), nennung_person(p, 2));
    let paar = |a: i64, b: i64| -> bool {
        p.conn
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM personen_verschieden WHERE a = ?1 AND b = ?2)",
                [a.min(b), a.max(b)],
                |r| r.get(0),
            )
            .unwrap()
    };
    assert!(paar(x, rein) && paar(x, y) && !paar(y, rein));
}

#[test]
fn hier_umbenannte_person_behaelt_ihren_namen() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    let mut i = inhalt(vec![taufe()]);
    erstes(p, &i);
    let vater = nennung_person(p, 2);
    p.person_umbenennen(vater, "Michael", "Beispielmann")
        .unwrap();
    i["eintraege"][0]["personen"][1]["name"] = json!("Beyspiel");
    weiter(p, 2, &i);
    assert_eq!(
        p.person_ansicht(vater).unwrap().unwrap().name,
        "Michael Beispielmann"
    );
}

#[test]
fn neue_fundstelle_von_hand_verbindet_nicht_mit_dem_lesepult() {
    let mut b = beispiel();
    let quelle = b.b1.0;
    let p = &mut b.projekt;
    erstes(p, &inhalt(vec![taufe()]));
    p.fundstelle_speichern(
        None,
        &Erfassung {
            quelle,
            angabe: "S. 1".into(),
            haus: "114".into(),
            nennungen: vec![ErfassteNennung {
                rolle: "Besitzer".into(),
                vorname: "Michael".into(),
                nachname: "Beispiel".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(person_ids(p, "Beispiel").len(), 3);
}

#[test]
fn ehepaare_stehen_an_den_nennungen() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    let mut i = inhalt(vec![eintrag(
        1,
        "Trauung",
        "1809",
        "114",
        vec![
            person(1, "braeutigam", "Jörg", "A"),
            person(2, "braut", "Eva", "B"),
        ],
    )]);
    i["ehepaare"] = json!([[k(1), k(2)]]);
    erstes(p, &i);
    let n = |p: &Projekt| -> i64 {
        p.conn
            .query_row("SELECT count(*) FROM ehepaare", [], |r| r.get(0))
            .unwrap()
    };
    assert_eq!(n(p), 1);
    i["ehepaare"] = json!([]);
    weiter(p, 2, &i);
    assert_eq!(n(p), 0);
}

// ---- Mehrere Projekte, Entfernen, Sicherung

fn anderes(i: &Value) -> Value {
    let mut j = i.clone();
    j["herkunft"] = json!("aaaaaaaa4d5e4b7f8a6c1d2e3f405162");
    j["titel"] = json!("Musterdorf, Steuerlisten");
    let mut text = j.to_string();
    // eigene Kennungen für Einträge und Nennungen
    for n in [1, 2, 3, 1001] {
        text = text.replace(&k(n), &k(n + 50_000));
    }
    serde_json::from_str(&text).unwrap()
}

#[test]
fn zwei_lesepult_projekte_in_einem_dorf() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    let leer = ohne_lesepult(p);
    let lesbar = lesbar_ab(p);
    let i = inhalt(vec![taufe()]);
    erstes(p, &i);
    let nur_erstes = ohne_lesepult(p);
    let j = anderes(&i);
    erstes(p, &j);
    assert_eq!(p.lesepult_projekte().unwrap().len(), 2);
    // Entfällt im einen etwas, bleibt das andere unberührt
    let mut weg = j.clone();
    weg["eintraege"] = json!([]);
    assert_eq!(
        p.lesepult_uebernehmen(&datei(2, &weg), None)
            .unwrap()
            .fragen,
        1
    );
    assert_eq!(
        p.lesepult_fragen().unwrap()[0].projekt,
        "Musterdorf, Steuerlisten"
    );
    let e = p
        .lesepult_entfernen(j["herkunft"].as_str().unwrap())
        .unwrap();
    assert_eq!((e.fundstellen, e.geaendert.len()), (1, 0));
    assert_eq!(ohne_lesepult(p), nur_erstes);
    assert!(p.lesepult_fragen().unwrap().is_empty());
    p.lesepult_entfernen(H).unwrap();
    assert_eq!(ohne_lesepult(p), leer);
    assert_eq!(lesbar_ab(p), lesbar, "wieder für ältere Programme lesbar");
}

#[test]
fn entfernen_nennt_hier_geaendertes() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    erstes(p, &inhalt(vec![taufe()]));
    let (f, mut e) = maske(p, 1);
    e.bemerkung = "siehe auch S. 3".into();
    p.fundstelle_speichern(Some(f), &e).unwrap();
    assert_eq!(
        p.lesepult_entfernen_vorschau(H).unwrap().geaendert,
        ["Musterdorf, Kirchenbücher, Band V: SAM_1, Z. 4–5"]
    );
}

#[test]
fn rueckgaengig_stellt_den_inhalt_wieder_her() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    let vorher = alles(p);
    let stand = p.stand_sichern().unwrap();
    erstes(p, &inhalt(vec![taufe()]));
    assert_ne!(alles(p), vorher);
    p.stand_herstellen(&stand).unwrap();
    assert_eq!(alles(p), vorher);
}

#[test]
fn sicherung_hoechstens_einmal_am_tag() {
    let mut b = beispiel();
    // SQLite nennt den aufgelösten Pfad (unter macOS ist `/var` eine Verknüpfung)
    let ordner = b._dir.path().canonicalize().unwrap();
    let p = &mut b.projekt;
    let kopie = p.lesepult_sichern(H).unwrap().unwrap();
    assert_eq!(
        kopie.canonicalize().unwrap(),
        ordner.join("a.vor-lesepult-1.hausgeschichte")
    );
    erstes(p, &inhalt(vec![taufe()]));
    assert_eq!(p.lesepult_sichern(H).unwrap(), None);
    // ein anderes Lesepult-Projekt zum ersten Mal: wieder
    assert!(p.lesepult_sichern("anderes").unwrap().is_some());
    for _ in 0..6 {
        p.lesepult_sichern("anderes").unwrap();
    }
    let zahl = std::fs::read_dir(&ordner)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains("vor-lesepult"))
        .count();
    assert_eq!(zahl, 5);
}

#[test]
fn ki_traegt_in_lesepult_quellen_nichts_ein() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    erstes(p, &inhalt(vec![taufe()]));
    let quelle = p
        .quellen_info()
        .unwrap()
        .into_iter()
        .find(|q| q.aus_lesepult)
        .unwrap()
        .id;
    let d = p.durchgang_beginnen("KI", "Test").unwrap();
    let f = crate::KiFundstelle {
        erfassung: Erfassung {
            quelle,
            angabe: "S. 1".into(),
            originaltext: "x".into(),
            ..Default::default()
        },
        unsicher: vec![],
    };
    let fehler = p.ki_fundstellen_eintragen(d, &[f]).unwrap_err().to_string();
    assert!(fehler.contains("Lesepult"), "{fehler}");
}

#[test]
fn eintraege_eines_anderen_projekts_werden_abgelehnt() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    let i = inhalt(vec![taufe()]);
    erstes(p, &i);
    let vorher = alles(p);
    let mut j = i.clone();
    j["herkunft"] = json!("bbbbbbbb4d5e4b7f8a6c1d2e3f405162");
    let u = datei(1, &j);
    let z = p.lesepult_vorschau(&u).unwrap().zuordnung();
    assert!(p.lesepult_uebernehmen(&u, Some(&z)).is_err());
    assert_eq!(alles(p), vorher, "unverändert");
}

#[test]
fn vorhandene_quelle_waehlen() {
    let mut b = beispiel();
    let b1 = b.b1.0;
    let p = &mut b.projekt;
    let u = datei(1, &inhalt(vec![taufe()]));
    let mut z = p.lesepult_vorschau(&u).unwrap().zuordnung();
    z.baende.insert("V".into(), Some(b1));
    p.lesepult_uebernehmen(&u, Some(&z)).unwrap();
    assert_eq!(
        p.fundstelle(fundstelle(p, 1)).unwrap().unwrap().quelle_id,
        b1
    );
    p.lesepult_entfernen(H).unwrap();
    assert!(p.quellen_info().unwrap().iter().any(|q| q.id == b1));
}

// ---- Vergleichen

/// Zwei Taufen in verschiedenen Häusern, dieselben Eltern (Michael und Eva Beispiel).
fn zwei_taufen() -> Value {
    let taufe = |n: u32, jahr: &str, haus: &str| {
        let mut vater = person(10 * n, "vater", "Michael", "Beispiel");
        vater["beruf"] = json!("Müller");
        eintrag(
            n,
            "Taufe",
            jahr,
            haus,
            vec![vater, person(10 * n + 1, "mutter", "Eva", "Beispiel")],
        )
    };
    let mut i = inhalt(vec![taufe(1, "1808", "114"), taufe(2, "1811", "115")]);
    i["ehepaare"] = json!([[k(10), k(11)], [k(20), k(21)]]);
    i
}

#[test]
fn vergleich_nennt_beruf_und_ehepartner() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    erstes(p, &zwei_taufen());
    let ids = (nennung_person(p, 10), nennung_person(p, 20));
    let gruppen = p.personen_ueber_haeuser().unwrap();
    let h = gruppen
        .iter()
        .flat_map(|g| &g.hinweise)
        .find(|h| (h.a, h.b) == ids)
        .unwrap();
    let texte: Vec<String> = h.einschaetzungen.iter().map(|e| e.als_text()).collect();
    assert_eq!(
        texte,
        ["beide mit Eva Beispiel verheiratet, beide Müller", "Umzug?"],
        "dasselbe Kirchenbuch spricht nicht dagegen"
    );
    let a = p.person_ansicht(ids.0).unwrap().unwrap();
    assert_eq!(a.ehepartner[0].name, "Eva Beispiel");
    let n = &a.haeuser[0].nennungen[0];
    assert_eq!(n.ehepartner.as_deref(), Some("Eva Beispiel"));
    assert_eq!(n.angabe, "SAM_1, Z. 4–5");
}

#[test]
fn erschlossenes_haus_ist_kein_beleg() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    let mut i = zwei_taufen();
    i["eintraege"][1]["haus"]["nummer"] = json!("114");
    i["eintraege"][1]["haus"]["vermutet"] = json!(true);
    i["eintraege"][1]["personen"][0]["namenshilfe"] = json!(true);
    erstes(p, &i);
    let g = p
        .aehnliche_namen()
        .unwrap()
        .into_iter()
        .find(|g| g.nr == "114" && g.personen[0].name.starts_with("Michael"))
        .unwrap();
    assert_eq!(
        g.gemeinsam(),
        ["beide mit Eva Beispiel verheiratet", "beide Müller"]
    );
    let n = &g.personen[1].nennungen[0];
    assert!(n.haus_vermutet && n.namenshilfe);
    assert!(!g.personen[0].nennungen[0].haus_vermutet);
}

#[test]
fn erschlossenes_haus_verbindet_keine_zaehlungen() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    zwei_zaehlungen(p);
    let mut i = zwei_taufen();
    i["ehepaare"] = json!([]);
    i["eintraege"][0]["haus"]["zaehlung"] = json!("Zählung 1796");
    i["eintraege"][1]["haus"]["zaehlung"] = json!("Zählung 1817");
    i["eintraege"][1]["haus"]["vermutet"] = json!(true);
    erstes(p, &i);
    let haus = |p: &Projekt, n: u32| -> i64 {
        p.conn
            .query_row(
                "SELECT haus_id FROM citations WHERE id = ?1",
                [fundstelle(p, n)],
                |r| r.get(0),
            )
            .unwrap()
    };
    p.zuordnung_setzen(
        haus(p, 1),
        haus(p, 2),
        crate::ZuordnungsStatus::Sicher,
        None,
    )
    .unwrap();
    let gleiches = |p: &Projekt| {
        p.personen_ueber_haeuser()
            .unwrap()
            .iter()
            .flat_map(|g| &g.hinweise)
            .any(|h| {
                h.einschaetzungen
                    .iter()
                    .any(|e| e.art() == "gleiches Haus, andere Zählung")
                    && [h.a, h.b].contains(&nennung_person(p, 20))
            })
    };
    assert!(!gleiches(p));
    i["eintraege"][1]["haus"]["vermutet"] = json!(false);
    weiter(p, 2, &i);
    assert!(gleiches(p));
}

/// Wie lange ein großes Kirchenbuch braucht: `cargo test --release -p kern --lib grosses_kirchenbuch
/// -- --ignored --nocapture`
#[test]
#[ignore]
fn grosses_kirchenbuch() {
    use std::time::Instant;
    let mut b = beispiel();
    let p = &mut b.projekt;
    let namen = ["Weber", "Huber", "Schmitt", "Beck", "Vogel", "Kraus"];
    let vor = ["Georg", "Anna", "Michael", "Eva", "Hans", "Barbara", "Adam"];
    let eintraege = (0..5000u32)
        .map(|n| {
            // 600 verschiedene Familiennamen, wie in einer größeren Pfarrei
            let name = format!("{}{}", namen[n as usize % 6], (n / 6) % 100);
            let mut kind = person(3 * n + 1, "hauptperson", vor[n as usize % 7], &name);
            kind["vater"] = json!(k(3 * n + 2));
            kind["mutter"] = json!(k(3 * n + 3));
            let vater = person(3 * n + 2, "vater", vor[n as usize % 5], &name);
            let mutter = person(3 * n + 3, "mutter", vor[(n as usize + 1) % 7], &name);
            eintrag(
                n + 1,
                "Taufe",
                &(1750 + n / 60).to_string(),
                &(n % 200 + 1).to_string(),
                vec![kind, vater, mutter],
            )
        })
        .collect();
    let mut i = inhalt(eintraege);
    let miss = |was: &str, t: Instant| println!("{was}: {:?}", t.elapsed());
    let t = Instant::now();
    erstes(p, &i);
    miss("erstes Einlesen", t);
    i["eintraege"][0]["seite"] = json!("SAM_9999");
    let t = Instant::now();
    assert_eq!(weiter(p, 2, &i).geaendert, 1);
    miss("eine Änderung", t);
    let t = Instant::now();
    let paare = p.personen_ueber_haeuser().unwrap().len();
    miss(&format!("Personen über Häuser ({paare})"), t);
    let t = Instant::now();
    p.familiennamen().unwrap();
    miss("Familiennamen", t);
    let t = Instant::now();
    p.haeuser_kurz().unwrap();
    miss("Häuserliste", t);
}

#[test]
fn eintraege_der_ki_aus_dem_lesepult_sind_hier_zu_pruefen() {
    let mut b = beispiel();
    let p = &mut b.projekt;
    let vorher = p.pruef_ids(None).unwrap();
    let ki = |geprueft: bool| json!({ "programm": "Claude", "geprueft": geprueft });
    let mut sicher = taufe();
    sicher["ki"] = ki(false);
    let mut unsicher = eintrag(
        2,
        "Tod",
        "1810-01-01",
        "114",
        vec![person(9, "hauptperson", "Ida", "Muster")],
    );
    unsicher["ki"] = ki(false);
    unsicher["pruefen"] = json!([{ "feld": "datum", "grund": "schwer lesbar" }]);
    let mut mensch = eintrag(
        3,
        "Tod",
        "1811-01-01",
        "114",
        vec![person(10, "hauptperson", "Max", "Muster")],
    );
    mensch["pruefen"] = unsicher["pruefen"].clone();
    erstes(
        p,
        &inhalt(vec![sicher.clone(), unsicher.clone(), mensch.clone()]),
    );
    let (s, u, m) = (fundstelle(p, 1), fundstelle(p, 2), fundstelle(p, 3));
    let stand = |p: &Projekt, id| p.fundstelle(id).unwrap().unwrap().pruefstand;
    use crate::Pruefstand::*;
    assert_eq!(
        [stand(p, s), stand(p, u), stand(p, m)],
        [KiUngeprueft, KiUnsicher, Unsicher]
    );
    // unsichere zuerst; was ein Mensch dort offen ließ, bleibt dort
    let liste = p.pruef_ids(None).unwrap();
    assert_eq!(liste.len(), vorher.len() + 2);
    assert_eq!(liste.last(), Some(&s));
    assert!(liste.contains(&u) && !liste.contains(&m));
    assert_eq!(p.lesepult_ki_offene().unwrap(), [u, s]);
    assert!(p.als_geprueft(m).is_err());
    assert_eq!(
        p.fundstelle(s).unwrap().unwrap().pruefgruende,
        ["von KI eingetragen"]
    );

    // hier geprüft und bearbeitet: Dieselbe Übergabe überschreibt es nicht
    p.als_geprueft(s).unwrap();
    p.als_geprueft(u).unwrap();
    let (_, mut e) = maske(p, 2);
    e.nennungen[0].beruf = "Weber".into();
    p.fundstelle_speichern(Some(u), &e).unwrap();
    assert_eq!(p.pruef_ids(None).unwrap(), vorher);
    let mut verschoben = sicher.clone();
    verschoben["zeilen"] = json!([7, 8]);
    weiter(
        p,
        2,
        &inhalt(vec![mensch.clone(), verschoben, unsicher.clone()]),
    );
    assert_eq!([stand(p, s), stand(p, u)], [Geprueft, Geprueft]);
    let f = p.fundstelle(u).unwrap().unwrap();
    assert_eq!(f.nennungen[0].beruf.as_deref(), Some("Weber"));

    // dort geändert: wieder zu prüfen, bis es dort oder hier jemand bestätigt
    sicher["personen"][1]["beruf"] = json!("Schmied");
    weiter(
        p,
        3,
        &inhalt(vec![sicher.clone(), unsicher.clone(), mensch.clone()]),
    );
    assert_eq!([stand(p, s), stand(p, u)], [KiUngeprueft, Geprueft]);
    sicher["ki"] = ki(true);
    weiter(p, 4, &inhalt(vec![sicher, unsicher, mensch]));
    assert_eq!(stand(p, s), Geprueft);
    assert!(
        p.fundstelle(s)
            .unwrap()
            .unwrap()
            .lesepult
            .unwrap()
            .ki
            .is_some()
    );
}
