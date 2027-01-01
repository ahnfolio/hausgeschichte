//! Sehen, wo die KI arbeitet, sie anhalten und sich etwas zeigen lassen.

mod gemeinsam;

use std::path::PathBuf;

use hausgeschichte_app::app::{App, Message, Workspace};
use hausgeschichte_app::freigabe;
use hausgeschichte_app::mcp::{Quellen, antwort};
use hausgeschichte_app::taetigkeit::{Stelle, Taetigkeit};
use serde_json::{Value, json};

struct Dorf {
    _dir: tempfile::TempDir,
    app: App,
    q: Quellen,
}

impl Dorf {
    fn neu() -> Dorf {
        let (dir, app) = gemeinsam::haselbronn();
        let zuletzt = dir.path().join("zuletzt.json");
        freigabe::setzen(Some(&zuletzt), &app.projekt().unwrap().pfad, true).unwrap();
        let q = Quellen {
            zuletzt: Some(zuletzt),
            ..Default::default()
        };
        Dorf { _dir: dir, app, q }
    }

    fn rufen(&self, name: &str, mut a: Value) -> Result<Value, String> {
        a["projekt"] = json!("haselbronn");
        let m = json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call",
            "params": {"name": name, "arguments": a}});
        let r = antwort(&self.q, m.to_string().as_bytes()).unwrap();
        let text = r["result"]["content"][0]["text"].as_str().unwrap();
        match r["result"]["isError"] == true {
            true => Err(text.into()),
            false => Ok(serde_json::from_str(text).unwrap()),
        }
    }

    fn datei(&self, name: &str) -> PathBuf {
        self.q.zuletzt.as_ref().unwrap().with_file_name(name)
    }

    /// Lässt die Meldung so alt aussehen.
    fn altern(&self, name: &str, sekunden: u64) {
        let text = std::fs::read_to_string(self.datei(name)).unwrap();
        let mut t: Taetigkeit = serde_json::from_str(&text).unwrap();
        t.zeit -= sekunden * 1000;
        std::fs::write(self.datei(name), serde_json::to_string(&t).unwrap()).unwrap();
    }

    fn takt(&mut self) {
        let _ = self.app.update(Message::FremdPruefen);
    }

    fn durchgang(&self) -> i64 {
        self.rufen("durchgang_beginnen", json!({"beschreibung": "Probe"}))
            .unwrap()["durchgang"]
            .as_i64()
            .unwrap()
    }
}

#[test]
fn lesen_ist_zu_sehen_und_verschwindet() {
    let mut d = Dorf::neu();
    d.takt();
    assert!(d.app.projekt().unwrap().ki_taetigkeit.is_none());
    d.rufen("haus_lesen", json!({"nummer": "102"})).unwrap();
    d.takt();
    let g = d.app.projekt().unwrap().ki_taetigkeit.clone().unwrap();
    assert!(!g.taetigkeit.schreibt);
    assert_eq!(g.ort, "Haus 102");
    let (z, nr) = g.haus.clone().unwrap();
    assert!(g.ist_haus(z, &nr) && !g.ist_haus(z, "101"));

    d.altern("ki-taetigkeit.json", 60);
    d.takt();
    assert!(d.app.projekt().unwrap().ki_taetigkeit.is_none());
}

#[test]
fn kaputt_oder_fremd_stoert_nicht() {
    let mut d = Dorf::neu();
    std::fs::write(d.datei("ki-taetigkeit.json"), "{\"prog").unwrap();
    std::fs::write(d.datei("ki-zeigen.json"), "[]").unwrap();
    d.takt();
    assert!(d.app.projekt().unwrap().ki_taetigkeit.is_none());
    d.rufen("haus_lesen", json!({"nummer": "102"})).unwrap();
    let datei = d.datei("ki-taetigkeit.json");
    let mut t: Taetigkeit =
        serde_json::from_str(&std::fs::read_to_string(&datei).unwrap()).unwrap();
    t.projekt = "anderswo.hausgeschichte".into();
    std::fs::write(&datei, serde_json::to_string(&t).unwrap()).unwrap();
    d.takt();
    assert!(d.app.projekt().unwrap().ki_taetigkeit.is_none());
}

#[test]
fn was_sie_eintraegt_ist_die_stelle_und_klick_fuehrt_hin() {
    let mut d = Dorf::neu();
    let g = d.durchgang();
    let r = d
        .rufen(
            "fundstellen_eintragen",
            json!({"durchgang": g, "quelle": 1, "fundstellen": [
                {"angabe": "S. 1", "wortlaut": "Eva Neu", "personen": [{"nachname": "Neu"}]},
                {"angabe": "S. 2", "wortlaut": "Ida Neu", "haus": "102", "personen": [{"nachname": "Neu"}]},
            ]}),
        )
        .unwrap();
    let id = r["fundstellen"][1]["fundstelle"].as_i64().unwrap();
    d.takt();
    let g = d.app.projekt().unwrap().ki_taetigkeit.clone().unwrap();
    assert_eq!(g.taetigkeit.stelle, Some(Stelle::Fundstelle(id)));
    assert!(g.taetigkeit.schreibt && g.ist_fundstelle(id));
    assert!(g.ort.ends_with(", S. 2"), "{}", g.ort);
    assert_eq!(g.haus.unwrap().1, "102");
    let _ = d.app.update(Message::KiStelleZeigen);
    let p = d.app.projekt().unwrap();
    assert_eq!(p.workspace, Workspace::Quellen);
    assert_eq!(p.fundstelle_markiert, Some(id));
}

#[test]
fn anhalten_sperrt_den_naechsten_eintrag() {
    let mut d = Dorf::neu();
    let g = d.durchgang();
    d.takt();
    assert!(d.app.projekt().unwrap().ki_frei);
    let _ = d.app.update(Message::KiAnhalten);
    assert!(!d.app.projekt().unwrap().ki_frei);
    assert!(
        d.app
            .meldung
            .as_ref()
            .unwrap()
            .text
            .starts_with("Angehalten")
    );
    let f = d
        .rufen("quelle_eintragen", json!({"durchgang": g, "titel": "X"}))
        .unwrap_err();
    assert!(f.contains("nur lesen"), "{f}");
    d.rufen("haus_lesen", json!({"nummer": "102"})).unwrap();
}

#[test]
fn zeigen_springt_einmal() {
    let mut d = Dorf::neu();
    d.rufen("zeigen", json!({"nummer": "102"})).unwrap();
    d.takt();
    assert_eq!(d.app.projekt().unwrap().haus.as_ref().unwrap().nr, "102");
    // danach darf der Nutzer weggehen
    let _ = d.app.update(Message::AlleHaeuser);
    d.takt();
    assert!(d.app.projekt().unwrap().haus.is_none());

    for (was, ok) in [
        (json!({}), false),
        (json!({"nummer": "102", "quelle": 1}), false),
        (json!({"quelle": 999}), false),
        (json!({"person": 999_999}), false),
        (json!({"quelle": 2}), true),
    ] {
        assert_eq!(d.rufen("zeigen", was.clone()).is_ok(), ok, "{was}");
    }
    d.takt();
    let p = d.app.projekt().unwrap();
    assert_eq!(
        (p.workspace, p.quelle_gewaehlt),
        (Workspace::Quellen, Some(2))
    );
}

#[test]
fn zeigen_nimmt_keine_eingabe_weg_und_kommt_nicht_zu_spaet() {
    let mut d = Dorf::neu();
    let _ = d.app.update(Message::FundstelleNeu);
    d.rufen("zeigen", json!({"nummer": "102"})).unwrap();
    d.takt();
    let p = d.app.projekt().unwrap();
    assert!(p.erfassung.is_some() && p.haus.is_none());
    assert!(d.app.meldung.as_ref().unwrap().text.contains("Haus 102"));
    d.rufen("haus_lesen", json!({"nummer": "102"})).unwrap();
    d.takt();
    let _ = d.app.update(Message::KiStelleZeigen);
    assert!(d.app.projekt().unwrap().erfassung.is_some());

    let _ = d.app.update(Message::ErfAbbrechen);
    d.rufen("zeigen", json!({"nummer": "102"})).unwrap();
    d.altern("ki-zeigen.json", 60);
    let _ = d.app.update(Message::AlleHaeuser);
    d.takt();
    assert!(d.app.projekt().unwrap().haus.is_none());
}
