//! `Hausgeschichte --mcp`: Dateien im Ordner „Austausch“ und neue Projekte.

mod gemeinsam;

use std::path::PathBuf;

use hausgeschichte_app::freigabe;
use hausgeschichte_app::mcp::{Quellen, antwort};
use kern::Projekt;
use serde_json::{Value, json};

struct Ort {
    _dir: tempfile::TempDir,
    basis: PathBuf,
    q: Quellen,
}

fn ort(neue_erlaubt: bool) -> Ort {
    let dir = tempfile::tempdir().unwrap();
    let basis = dir.path().join("Hausgeschichte");
    std::fs::create_dir_all(basis.join("Austausch")).unwrap();
    let zuletzt = dir.path().join("zuletzt.json");
    if neue_erlaubt {
        freigabe::neue_projekte_setzen(Some(&zuletzt), true).unwrap();
    }
    let q = Quellen {
        zuletzt: Some(zuletzt),
        beispiel: vec![basis.clone()],
        ..Default::default()
    };
    Ort {
        _dir: dir,
        basis,
        q,
    }
}

impl Ort {
    fn rufen(&self, name: &str, a: Value) -> Result<Value, String> {
        let m = json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call",
            "params": {"name": name, "arguments": a}});
        let r = antwort(&self.q, m.to_string().as_bytes()).unwrap();
        let text = r["result"]["content"][0]["text"].as_str().unwrap();
        if r["result"]["isError"] == true {
            Err(text.to_owned())
        } else {
            Ok(serde_json::from_str(text).unwrap())
        }
    }

    fn im(&self, name: &str, mut a: Value) -> Result<Value, String> {
        a["projekt"] = json!("Probedorf");
        self.rufen(name, a)
    }

    fn hineinlegen(&self, name: &str, inhalt: &[u8]) {
        std::fs::write(self.basis.join("Austausch").join(name), inhalt).unwrap();
    }

    fn beginnen(&self) -> Value {
        self.im("durchgang_beginnen", json!({"beschreibung": "Dateien"}))
            .unwrap()["durchgang"]
            .clone()
    }

    fn projekt(&self) -> Projekt {
        Projekt::oeffnen(&self.basis.join("Probedorf.hausgeschichte")).unwrap()
    }
}

fn mit_projekt() -> Ort {
    let o = ort(true);
    let a = o
        .rufen("projekt_anlegen", json!({"name": "Probedorf"}))
        .unwrap();
    assert_eq!(a["projekt"], "Probedorf", "{a}");
    o
}

const LISTE: &str =
    "Hausnr.;Name;Beruf;Jahr\n1;Georg Maier;Bauer;1820\n2;Hans Kurz;Schmied;1821\n;ohne Nummer;;\n";

#[test]
fn neue_projekte_nur_mit_erlaubnis_und_nie_ueber_altes() {
    let o = ort(false);
    let f = o
        .rufen("projekt_anlegen", json!({"name": "Probedorf"}))
        .unwrap_err();
    assert!(f.contains("Einstellungen › KI"), "{f}");
    assert!(!o.basis.join("Probedorf.hausgeschichte").exists());

    let o = mit_projekt();
    let u = o.im("projekt_uebersicht", json!({})).unwrap();
    assert_eq!(u["ki_darf_eintragen"], true);
    let datei = o.basis.join("Probedorf.hausgeschichte");
    let vorher = std::fs::read(&datei).unwrap();
    o.rufen("projekt_anlegen", json!({"name": "Probedorf"}))
        .unwrap_err();
    assert_eq!(std::fs::read(&datei).unwrap(), vorher);
    for n in ["", "../..", "CON"] {
        o.rufen("projekt_anlegen", json!({"name": n})).unwrap_err();
    }
    o.rufen("projekt_anlegen", json!({"name": "../../Weg"}))
        .unwrap();
    assert!(!o.basis.join("../../Weg.hausgeschichte").exists());
}

#[test]
fn tabelle_ansehen_einlesen_und_zuruecknehmen() {
    let o = mit_projekt();
    o.hineinlegen("liste.csv", LISTE.as_bytes());
    let l = o.rufen("austausch_auflisten", json!({})).unwrap();
    assert_eq!(l["dateien"][0]["art"], "tabelle", "{l}");

    let v = o
        .im("tabelle_ansehen", json!({"dateien": ["liste.csv"]}))
        .unwrap();
    assert_eq!(v["gelesen_als"]["spalten"]["A"], "hausnummer", "{v}");
    assert!(v["vorschau"]["eintraege"].as_u64().unwrap() >= 2, "{v}");
    let angaben = json!({"dateien": ["liste.csv"], "spalten": {"D": "nicht_uebernehmen"},
        "rolle": "Besitzer"});
    let v = o.im("tabelle_ansehen", angaben.clone()).unwrap();
    assert_eq!(
        v["vorschau"]["die_ersten"][0]["personen"][0]["rolle"], "Besitzer",
        "{v}"
    );
    for falsch in [
        json!({"dateien": ["../liste.csv"]}),
        json!({"dateien": []}),
        json!({"dateien": ["liste.csv"], "spalten": {"Z": "name"}}),
        json!({"dateien": ["liste.csv"], "spalten": {"A": "name"}}),
    ] {
        o.im("tabelle_ansehen", falsch).unwrap_err();
    }

    let nr = o.beginnen();
    let mut a = angaben;
    a["durchgang"] = nr.clone();
    a["begruendung"] = json!("vom Nutzer gewünscht");
    o.im("tabelle_importieren", a.clone()).unwrap_err(); // ohne Titel
    assert_eq!(o.projekt().quellen_info().unwrap().len(), 0);
    a["titel"] = json!("Steuerliste 1820");
    let e = o.im("tabelle_importieren", a).unwrap();
    assert_eq!(e["eingetragen"], v["vorschau"]["eintraege"], "{e}");
    let p = o.projekt();
    assert_eq!(p.quellen_info().unwrap().len(), 1);
    assert!(!p.haeuser_kurz().unwrap().is_empty());
    drop(p);
    o.im(
        "aenderung_zuruecknehmen",
        json!({"durchgang": nr, "aenderung": e["aenderung"]}),
    )
    .unwrap();
    let p = o.projekt();
    assert!(p.quellen_info().unwrap().is_empty());
    assert!(p.haeuser_kurz().unwrap().is_empty());
}

#[test]
fn brandkataster_plan_und_export() {
    let o = mit_projekt();
    let mut namen = Vec::new();
    for p in gemeinsam::ods() {
        let n = p.file_name().unwrap().to_str().unwrap().to_owned();
        o.hineinlegen(&n, &std::fs::read(&p).unwrap());
        namen.push(n);
    }
    let nr = o.beginnen();
    let start = std::time::Instant::now();
    let b = o
        .im(
            "tabelle_importieren",
            json!({"durchgang": nr, "dateien": namen, "begruendung": "gewünscht"}),
        )
        .unwrap();
    let datei = o.basis.join("Probedorf.hausgeschichte");
    println!(
        "Import {:?}, {} Bytes",
        start.elapsed(),
        datei.metadata().unwrap().len()
    );
    assert!(b["eingetragen"].as_u64().unwrap() > 100, "{b}");
    assert!(o.projekt().haeuser_kurz().unwrap().len() > 50);
    // ein zweites Mal geht es nicht, die Häuser sind ja schon da
    o.im(
        "tabelle_importieren",
        json!({"durchgang": nr, "dateien": namen, "begruendung": "gewünscht"}),
    )
    .unwrap_err();

    let svg = std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../beispiel/Hausnummernplan 1833.svg"),
    )
    .unwrap();
    o.hineinlegen("plan.svg", &svg);
    let k = o
        .im(
            "karte_importieren",
            json!({"durchgang": nr, "datei": "plan.svg", "name": "Plan 1833", "jahr": 1833,
                "begruendung": "gewünscht"}),
        )
        .unwrap();
    assert!(k["haeuser_auf_der_karte"].as_u64().unwrap() > 10, "{k}");
    assert_eq!(o.projekt().plaene().unwrap().len(), 1);

    let e = o.im("exportieren", json!({})).unwrap();
    let zweite = o.im("exportieren", json!({})).unwrap();
    assert_ne!(e["datei"], zweite["datei"]);
    let json: Value = serde_json::from_slice(
        &std::fs::read(o.basis.join("Austausch").join(e["datei"].as_str().unwrap())).unwrap(),
    )
    .unwrap();
    assert!(json.is_object());

    o.im(
        "aenderung_zuruecknehmen",
        json!({"durchgang": nr, "aenderung": k["aenderung"]}),
    )
    .unwrap();
    assert!(o.projekt().plaene().unwrap().is_empty());
    let start = std::time::Instant::now();
    o.im(
        "aenderung_zuruecknehmen",
        json!({"durchgang": nr, "aenderung": b["aenderung"]}),
    )
    .unwrap();
    println!("Zurück {:?}", start.elapsed());
    let p = o.projekt();
    assert!(p.quellen_info().unwrap().is_empty());
    assert!(p.haeuser_kurz().unwrap().is_empty());
}

#[test]
fn projekte_im_austausch_sind_zu_lesen() {
    let o = ort(false);
    drop(Projekt::neu(&o.basis.join("Austausch/Fremd.hausgeschichte")).unwrap());
    let l = o.rufen("projekte_auflisten", json!({})).unwrap();
    assert!(l.to_string().contains("Fremd"), "{l}");
    let u = o
        .rufen("projekt_uebersicht", json!({"projekt": "Fremd"}))
        .unwrap();
    assert_eq!(u["ki_darf_eintragen"], false);
}
