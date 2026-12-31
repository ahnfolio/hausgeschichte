//! Export „hausgeschichte/1“ mit Zählungen, Zuordnungen, Personen, Besitzerfolge und Plan.

use kern::karte::NeuerPlan;
use kern::{
    ErfassteNennung, Erfassung, Folge, NeueFundstelle, NeueQuelle, Projekt, ZuordnungsStatus,
};
use serde_json::{Value, json};

fn quelle(sig: &str, von: i32, bis: i32) -> NeueQuelle {
    NeueQuelle {
        titel: format!("Brandkataster {sig}"),
        typ: Some("Brandkataster".into()),
        signatur: Some(sig.into()),
        von: Some(von),
        bis: Some(bis),
        ..Default::default()
    }
}

fn nennung(vor: &str, nach: &str, folge: Option<Folge>) -> ErfassteNennung {
    ErfassteNennung {
        rolle: "Besitzer".into(),
        vorname: vor.into(),
        nachname: nach.into(),
        folge,
        ..Default::default()
    }
}

/// Ein Haus 180 (Zählung 1817), früher Nr. 179 ½ (Zählung 1796, sicher zugeordnet), mit
/// gemeinsamen Besitzern und einem Nachfolger; Haus 181 nur als Vorschlag; ein Plan.
const PLAN: &str = r##"<?xml version="1.0"?>
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 100">
  <path id="a" style="fill:#ff5555" d="M 0,0 H 40 V 40 H 0 Z"/>
  <text x="10" y="25" style="font-size:10px">180</text>
  <path id="w" d="M 60 50 L 140 50 L 140 90 L 60 90 Z" fill="#78b3b3"/>
  <text x="5" y="98" style="font-size:4px">Hauptstraße</text>
</svg>"##;

struct Beispiel {
    _dir: tempfile::TempDir,
    p: Projekt,
}

fn beispiel() -> Beispiel {
    let dir = tempfile::tempdir().unwrap();
    let mut p = Projekt::neu(&dir.path().join("x.hausgeschichte")).unwrap();
    let z96 = p
        .zaehlung_anlegen("Zählung 1796", Some(1796), Some(1817))
        .unwrap();
    let z17 = p
        .zaehlung_anlegen("Zählung 1817", Some(1817), None)
        .unwrap();
    let (b1, b2, b4) = p
        .transaktion(|s| {
            let b1 = s.quelle_anlegen(&quelle("B VII 1", 1796, 1817))?;
            let b2 = s.quelle_anlegen(&quelle("B VII 2", 1796, 1817))?;
            let b4 = s.quelle_anlegen(&quelle("B VII 4", 1817, 1871))?;
            s.quelle_in_zaehlung(b1, z96)?;
            s.quelle_in_zaehlung(b2, z96)?;
            s.quelle_in_zaehlung(b4, z17)?;
            Ok((b1.0, b2.0, b4.0))
        })
        .unwrap();
    p.abschrift_setzen(b2, Some(b1)).unwrap();
    p.fundstelle_speichern(
        None,
        &Erfassung {
            quelle: b1,
            angabe: "Nr. 179 ½".into(),
            haus: "179 ½".into(),
            nennungen: vec![nennung("Hans", "Graus", None)],
            ..Default::default()
        },
    )
    .unwrap();
    let f180 = p
        .fundstelle_speichern(
            None,
            &Erfassung {
                quelle: b4,
                angabe: "Nr. 180".into(),
                haus: "180".into(),
                nennungen: vec![
                    nennung("Joseph", "Hepp", None),
                    nennung("Joseph", "Miltenberger", Some(Folge::Gemeinsam)),
                    nennung("Adam", "Hepp", Some(Folge::Nachfolger)),
                ],
                ..Default::default()
            },
        )
        .unwrap();
    p.fundstelle_speichern(
        None,
        &Erfassung {
            quelle: b4,
            angabe: "Nr. 181".into(),
            haus: "181".into(),
            nennungen: vec![nennung("Eva", "Kraus", None)],
            ..Default::default()
        },
    )
    .unwrap();
    p.transaktion(|s| {
        let h = s.haus_in(z96, "182")?;
        s.fundstelle_anlegen(&NeueFundstelle {
            quelle: kern::QuelleId(b1),
            haus: Some(h),
            angabe: "Nr. 182".into(),
            originaltext: Some("182\tN.N.".into()),
            zeilen: None,
            pruefgruende: vec!["Name unsicher".into(), "Zeile 2: unbekannt".into()],
            lage: None,
            bemerkung: None,
        })?;
        Ok(())
    })
    .unwrap();
    let alt = p.haus_id(z96, "179 ½").unwrap().unwrap();
    let neu = p.haus_id(z17, "180").unwrap().unwrap();
    let h181 = p.haus_id(z17, "181").unwrap().unwrap();
    let h182 = p.haus_id(z96, "182").unwrap().unwrap();
    p.zuordnung_setzen(alt, neu, ZuordnungsStatus::Sicher, Some("gleiche Besitzer"))
        .unwrap();
    p.zuordnung_setzen(h182, h181, ZuordnungsStatus::Vorschlag, None)
        .unwrap();
    p.zuordnung_setzen(alt, h181, ZuordnungsStatus::Abgelehnt, None)
        .unwrap();
    let f = p.fundstelle(f180).unwrap().unwrap();
    p.als_vater_sohn(f.nennungen[0].person_id, f.nennungen[2].person_id)
        .unwrap();
    p.plan_importieren_svg(
        &NeuerPlan {
            name: "Hausnummernplan 1833".into(),
            zaehlung_id: z17,
            jahr: Some(1833),
            herkunft: Some("nachgezeichnet".into()),
            ..Default::default()
        },
        PLAN,
    )
    .unwrap();
    Beispiel { _dir: dir, p }
}

fn export(b: &Beispiel) -> (String, Value) {
    let text = kern::als_json(&b.p.exportieren("2026-11-24T10:00:00Z").unwrap());
    let json = serde_json::from_str(&text).unwrap();
    (text, json)
}

fn haus<'a>(json: &'a Value, zaehlung: &str, nr: &str) -> &'a Value {
    json["haeuser"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["zaehlung"] == zaehlung && h["nr"] == nr)
        .unwrap_or_else(|| panic!("Haus {nr} ({zaehlung}) fehlt"))
}

#[test]
fn format_bleibt_und_zaehlungen() {
    let b = beispiel();
    let (_, json) = export(&b);
    assert_eq!(json["format"], "hausgeschichte/1", "nur neue Felder");
    assert_eq!(
        json["zaehlungen"],
        json!([
            {"name": "Zählung 1796", "von": 1796, "bis": 1817},
            {"name": "Zählung 1817", "von": 1817, "bis": null}
        ]),
        "die leere Standardzählung fehlt"
    );
    assert_eq!(
        haus(&json, "Zählung 1817", "180")["zaehlung"],
        "Zählung 1817"
    );
    assert_eq!(haus(&json, "Zählung 1796", "179 ½")["sort"], 179.5);
}

#[test]
fn quellen_mit_abschrift() {
    let b = beispiel();
    let (_, json) = export(&b);
    let q = json["quellen"].as_array().unwrap();
    let b2 = q.iter().find(|q| q["id"] == "bvii2").unwrap();
    assert_eq!(b2["abschrift_von"], "bvii1");
    let b1 = q.iter().find(|q| q["id"] == "bvii1").unwrap();
    assert_eq!(b1["abschrift_von"], Value::Null);
}

#[test]
fn zuordnungen_ohne_abgelehnte() {
    let b = beispiel();
    let (_, json) = export(&b);
    assert_eq!(
        json["zuordnungen"],
        json!([
            {"alt": {"zaehlung": "Zählung 1796", "nr": "179 ½"},
             "neu": {"zaehlung": "Zählung 1817", "nr": "180"},
             "status": "sicher", "begruendung": "gleiche Besitzer"},
            {"alt": {"zaehlung": "Zählung 1796", "nr": "182"},
             "neu": {"zaehlung": "Zählung 1817", "nr": "181"},
             "status": "vorschlag", "begruendung": null}
        ])
    );
}

#[test]
fn pruefgrund_als_liste() {
    let b = beispiel();
    let (_, json) = export(&b);
    let f = &haus(&json, "Zählung 1796", "182")["fundstellen"][0];
    assert_eq!(f["status"], "pruefen");
    assert_eq!(
        f["pruefgrund"],
        json!(["Name unsicher", "Zeile 2: unbekannt"])
    );
    let ok = &haus(&json, "Zählung 1817", "180")["fundstellen"][0];
    assert_eq!(ok["pruefgrund"], json!([]));
}

#[test]
fn personen_mit_id_und_vater() {
    let b = beispiel();
    let (_, json) = export(&b);
    let nennungen = &haus(&json, "Zählung 1817", "180")["fundstellen"][0]["personen"];
    let id = |i: usize| nennungen[i]["person_id"].as_str().unwrap().to_string();
    let (joseph, adam) = (id(0), id(2));
    assert!(joseph.starts_with('p'), "{joseph}");
    assert_ne!(joseph, adam);
    let personen = json["personen"].as_array().unwrap();
    let person = |id: &str| personen.iter().find(|p| p["id"] == id).unwrap();
    assert_eq!(person(&joseph)["name"], "Joseph Hepp");
    assert_eq!(person(&joseph)["soehne"], json!([adam]));
    assert_eq!(person(&adam)["vater"], json!(joseph));
    assert_eq!(person(&adam)["berufe"], json!([]));
    assert_eq!(
        personen.len(),
        5,
        "Graus, Hepp, Miltenberger, Adam Hepp, Kraus"
    );
}

#[test]
fn besitzerfolge_ueber_zaehlungen_in_stufen() {
    let b = beispiel();
    let (_, json) = export(&b);
    let folge = haus(&json, "Zählung 1817", "180")["besitzerfolge"]
        .as_array()
        .unwrap();
    let namen: Vec<Vec<&str>> = folge
        .iter()
        .map(|s| {
            s["besitzer"]
                .as_array()
                .unwrap()
                .iter()
                .map(|b| b["name"].as_str().unwrap())
                .collect()
        })
        .collect();
    assert_eq!(
        namen,
        [
            vec!["Hans Graus"],
            vec!["Joseph Hepp", "Joseph Miltenberger"],
            vec!["Adam Hepp"],
        ]
    );
    assert_eq!(folge[1]["nachfolger"], false);
    assert_eq!(folge[2]["nachfolger"], true, "„nun“");
    let graus = &folge[0]["besitzer"][0];
    assert_eq!(graus["genannt"], Value::Null);
    assert_eq!(graus["zeitraum_quellen"], json!([1796, 1817]));
    assert_eq!(
        graus["belege"],
        json!([{"quelle": "bvii1", "angabe": "Nr. 179 ½", "rolle": "Besitzer", "jahr": null,
                "name_original": "Hans Graus",
                "als": {"zaehlung": "Zählung 1796", "nr": "179 ½"}, "ki_offen": false, "unsicher": false}])
    );
    let hepp = &folge[1]["besitzer"][0];
    assert_eq!(hepp["belege"][0]["als"], Value::Null, "eigenes Haus");
    assert_eq!(hepp["belege"][0]["quelle"], "bvii4");
    let id =
        haus(&json, "Zählung 1817", "180")["fundstellen"][0]["personen"][0]["person_id"].clone();
    assert_eq!(hepp["person_ids"], json!([id]));
}

#[test]
fn plan_mit_flaechen_und_beschriftungen() {
    let b = beispiel();
    let (text, json) = export(&b);
    let plaene = json["plaene"].as_array().unwrap();
    assert_eq!(plaene.len(), 1);
    let plan = &plaene[0];
    assert_eq!(plan["name"], "Hausnummernplan 1833");
    assert_eq!(plan["zaehlung"], "Zählung 1817");
    assert_eq!(plan["jahr"], 1833);
    assert_eq!(plan["herkunft"], "nachgezeichnet");
    assert_eq!(plan["rahmen"], json!([0.0, 0.0, 200.0, 100.0]));
    let flaechen = plan["flaechen"].as_array().unwrap();
    assert_eq!(flaechen.len(), 2);
    let h = flaechen.iter().find(|f| f["art"] == "haus").unwrap();
    assert_eq!(h["nr"], "180");
    assert_eq!(h["beschriftung"], "180");
    assert!(
        h["pfad"].as_str().unwrap().starts_with('M'),
        "{}",
        h["pfad"]
    );
    assert!(h["text"].is_array());
    assert_eq!(h["von"], Value::Null);
    let w = flaechen.iter().find(|f| f["art"] == "wasser").unwrap();
    assert_eq!(w["nr"], Value::Null);
    assert!(
        plan["beschriftungen"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["text"] == "Hauptstraße" && b["groesse"].is_number())
    );
    assert!(!text.contains("<svg"), "keine SVG-Grundlage im Export");
    assert!(!text.contains("kennung"));
}
