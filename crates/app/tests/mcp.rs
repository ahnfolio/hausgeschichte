//! `Hausgeschichte --mcp`: Auskunft für KI-Programme, am erfundenen Dorf Haselbronn.

mod gemeinsam;

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use hausgeschichte_app::mcp::{Quellen, antwort, dienen};
use serde_json::{Value, json};

fn dorf() -> (tempfile::TempDir, Quellen) {
    let (dir, app) = gemeinsam::haselbronn();
    drop(app);
    let q = Quellen {
        zuletzt: Some(dir.path().join("zuletzt.json")),
        ..Default::default()
    };
    (dir, q)
}

fn fragen(q: &Quellen, methode: &str, params: Value) -> Value {
    let m = json!({"jsonrpc": "2.0", "id": 7, "method": methode, "params": params});
    let a = antwort(q, m.to_string().as_bytes()).unwrap();
    assert_eq!(a["id"], 7);
    a
}

/// Ruft ein Werkzeug auf; `Err` ist der Fehlertext für die KI.
fn rufen(q: &Quellen, name: &str, a: Value) -> Result<Value, String> {
    let r = fragen(q, "tools/call", json!({"name": name, "arguments": a}));
    let text = r["result"]["content"][0]["text"].as_str().unwrap();
    if r["result"]["isError"] == true {
        Err(text.to_owned())
    } else {
        Ok(serde_json::from_str(text).unwrap())
    }
}

fn im_dorf(q: &Quellen, name: &str, mut a: Value) -> Result<Value, String> {
    a["projekt"] = json!("haselbronn");
    rufen(q, name, a)
}

fn inhalt(d: &Path) -> Vec<(std::ffi::OsString, Vec<u8>)> {
    let mut l: Vec<_> = std::fs::read_dir(d)
        .unwrap()
        .map(|e| e.unwrap())
        // wo die KI gerade ist, steht neben der Liste der Projekte
        .filter(|e| e.file_name() != "ki-taetigkeit.json")
        .map(|e| (e.file_name(), std::fs::read(e.path()).unwrap()))
        .collect();
    l.sort();
    l
}

#[test]
fn begruessung_und_werkzeuge() {
    let q = Quellen::default();
    let a = fragen(&q, "initialize", json!({"protocolVersion": "2025-06-18"}));
    assert_eq!(a["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(a["result"]["serverInfo"]["name"], "hausgeschichte");
    let a = fragen(&q, "initialize", json!({"protocolVersion": "1999-01-01"}));
    assert_eq!(a["result"]["protocolVersion"], "2025-11-25");
    let a = fragen(&q, "tools/list", json!({}));
    let l = a["result"]["tools"].as_array().unwrap();
    assert_eq!(l.len(), 35);
    for w in l {
        let schreibt = [
            "beispiel_oeffnen",
            "zeigen",
            "durchgang_zuruecknehmen",
            "durchgang_beginnen",
            "quelle_eintragen",
            "fundstellen_eintragen",
            "eintrag_berichtigen",
            "aendern",
            "aenderung_zuruecknehmen",
            "lesepult_einlesen",
            "vorschlagen",
            "projekt_anlegen",
            "tabelle_importieren",
            "karte_importieren",
            "exportieren",
        ]
        .contains(&w["name"].as_str().unwrap());
        assert_eq!(w["annotations"]["readOnlyHint"], !schreibt, "{w}");
        for n in w["inputSchema"]["required"].as_array().unwrap() {
            assert!(
                w["inputSchema"]["properties"][n.as_str().unwrap()].is_object(),
                "{w}"
            );
        }
        // jedes genannte Werkzeug gibt es auch
        let r = fragen(&q, "tools/call", json!({"name": w["name"]}));
        assert!(r["result"].is_object(), "{r}");
    }
}

#[test]
fn unsinn_beendet_den_server_nicht() {
    let q = Quellen::default();
    let ein = "kaputt\n\n[1]\n{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n\
               {\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"gibtesnicht\"}\n\
               {\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"loeschen\"}}\n\
               {\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"ping\"}\n";
    let mut aus = Vec::new();
    dienen(&q, ein.as_bytes(), &mut aus).unwrap();
    let a: Vec<Value> = String::from_utf8(aus)
        .unwrap()
        .lines()
        .map(|z| serde_json::from_str(z).unwrap())
        .collect();
    let codes: Vec<&Value> = a.iter().map(|a| &a["error"]["code"]).collect();
    assert_eq!(
        codes,
        [
            &json!(-32700),
            &json!(-32600),
            &json!(-32601),
            &json!(-32602),
            &Value::Null
        ]
    );
}

#[test]
fn vom_ueberblick_bis_zum_wortlaut() {
    let (dir, q) = dorf();
    let vorher = inhalt(dir.path());
    let l = rufen(&q, "projekte_auflisten", json!({})).unwrap();
    assert_eq!(
        l,
        json!({"projekte": [{"projekt": "haselbronn", "vorhanden": true}]})
    );
    let u = im_dorf(&q, "projekt_uebersicht", json!({})).unwrap();
    assert_eq!(u["quellen"].as_array().unwrap().len(), 5);
    let h = im_dorf(&q, "haus_lesen", json!({"nummer": "102"})).unwrap();
    let erster = h["besitzerfolge"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["name"] == "Martin Falkner")
        .unwrap();
    assert_eq!(erster["bis"], 1825);
    let gasthaus = h["gebaeude"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["gebaeude"] == "Gasthaus")
        .unwrap();
    assert_eq!(gasthaus["schaetzungen"][0]["gulden"], 550);
    let person = im_dorf(&q, "person_lesen", json!({"person": erster["personen"][0]})).unwrap();
    assert_eq!(person["name"], "Martin Falkner");
    let f = im_dorf(
        &q,
        "fundstelle_lesen",
        json!({"fundstelle": erster["belege"][0]["fundstelle"]}),
    )
    .unwrap();
    assert!(f["wortlaut"].to_string().contains("Falkner"), "{f}");
    assert_eq!(inhalt(dir.path()), vorher, "nichts geändert oder angelegt");
}

#[test]
fn nummer_als_zahl_und_als_bruch() {
    let (_d, q) = dorf();
    for (frage, nr) in [
        (json!(102), "102"),
        (json!("101 1/2"), "101 ½"),
        (json!(" 102 "), "102"),
    ] {
        let h = im_dorf(&q, "haus_lesen", json!({"nummer": frage})).unwrap();
        assert_eq!(h["nummer"], nr);
    }
}

#[test]
fn lange_listen_in_teilen() {
    let (_d, q) = dorf();
    let (mut ab, mut nummern) = (0, Vec::new());
    loop {
        let t = im_dorf(&q, "haeuser_auflisten", json!({"ab": ab, "hoechstens": 70})).unwrap();
        assert_eq!(t["insgesamt"], 165);
        nummern.extend(t["haeuser"].as_array().unwrap().clone());
        match t["weiter_mit_ab"].as_u64() {
            Some(n) => ab = n,
            None => break,
        }
    }
    assert_eq!(nummern.len(), 165);
    let t = im_dorf(&q, "haeuser_auflisten", json!({"ab": 9999})).unwrap();
    assert_eq!(t["haeuser"], json!([]));
    assert!(t.get("weiter_mit_ab").is_none());
    let t = im_dorf(&q, "haeuser_auflisten", json!({"hoechstens": 0})).unwrap();
    assert_eq!(t["haeuser"].as_array().unwrap().len(), 1);
}

#[test]
fn suchen_nennt_haus_und_personen() {
    let (_d, q) = dorf();
    let t = im_dorf(&q, "suchen", json!({"text": "falkner"})).unwrap();
    assert!(t["insgesamt"].as_u64().unwrap() > 0);
    assert!(
        t["personen"][0]["name"]
            .as_str()
            .unwrap()
            .contains("Falkner")
    );
    assert!(t.get("haus").is_none());
    let t = im_dorf(&q, "suchen", json!({"text": 102})).unwrap();
    assert_eq!(t["haus"], "102");
    // auch im Wortlaut, mit Ort und Umfeld
    let t = im_dorf(&q, "suchen", json!({"text": "scheuer"})).unwrap();
    let s = &t["in_fundstellen"]["stellen"][0];
    assert!(s["fundstelle"].is_i64() && s["wo"].is_string(), "{t}");
}

#[test]
fn ein_jahr_im_ganzen_dorf() {
    let (_d, q) = dorf();
    let j = |a: Value| im_dorf(&q, "jahr_uebersicht", a);
    let t = j(json!({"jahr": 1820, "hoechstens": 500})).unwrap();
    assert!(t["insgesamt"].as_u64().unwrap() > 50, "{}", t["insgesamt"]);
    let h = t["haeuser"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["nummer"] == "102")
        .unwrap();
    assert!(h.to_string().contains("Martin Falkner"), "{h}");
    for w in h["gebaeude"].as_array().unwrap() {
        assert!(w["jahr"].as_i64().is_none_or(|j| j <= 1820), "{w}");
    }
    assert_eq!(j(json!({"jahr": 1500})).unwrap()["insgesamt"], 0);
    j(json!({"jahr": 12})).unwrap_err();
    j(json!({})).unwrap_err();
}

#[test]
fn pruefstellen_nach_art_und_einzeln() {
    let (_d, q) = dorf();
    let arten = im_dorf(&q, "pruefstellen", json!({})).unwrap();
    let art = &arten["arten"][0];
    let faelle = im_dorf(&q, "pruefstellen", json!({"art": art["art"]})).unwrap();
    assert_eq!(faelle["insgesamt"], art["anzahl"]);
    assert!(faelle["faelle"][0]["grund"].is_string());
    let e = im_dorf(&q, "pruefstellen", json!({"art": "Unfug"})).unwrap_err();
    assert!(e.contains(art["art"].as_str().unwrap()), "{e}");
}

#[test]
fn falsche_angaben_werden_erklaert() {
    let (_d, q) = dorf();
    for (name, a, text) in [
        ("haus_lesen", json!({}), "„nummer“ fehlt"),
        ("haus_lesen", json!({"nummer": "9999"}), "Kein Haus"),
        (
            "haus_lesen",
            json!({"nummer": "102", "zaehlung": "1900"}),
            "Keine Zählung",
        ),
        ("person_lesen", json!({"person": "Müller"}), "ganze Zahl"),
        ("person_lesen", json!({"person": 999_999}), "Keine Person"),
        ("quelle_lesen", json!({"quelle": 999}), "Keine Quelle"),
        (
            "fundstelle_lesen",
            json!({"fundstelle": -1}),
            "Keine Fundstelle",
        ),
        ("suchen", json!({"text": "  "}), "„text“ fehlt"),
        ("pruefstellen", json!({"quelle": 999}), "Keine Quelle"),
    ] {
        let e = im_dorf(&q, name, a).unwrap_err();
        assert!(e.contains(text), "{name}: {e}");
    }
}

#[test]
fn nur_bekannte_projekte_mit_eindeutigem_namen() {
    let (dir, q) = dorf();
    let e = rufen(
        &q,
        "projekt_uebersicht",
        json!({"projekt": dir.path().join("haselbronn.hausgeschichte")}),
    )
    .unwrap_err();
    assert!(e.contains("Bekannt: haselbronn"), "{e}");
    // gleicher Name in einem anderen Ordner, und eine Datei, die es nicht mehr gibt
    let kopie = dir.path().join("Kopie");
    std::fs::create_dir(&kopie).unwrap();
    let original = dir.path().join("haselbronn.hausgeschichte");
    let zweite = kopie.join("haselbronn.hausgeschichte");
    std::fs::copy(&original, &zweite).unwrap();
    std::fs::write(
        q.zuletzt.as_ref().unwrap(),
        json!([original, zweite, dir.path().join("weg.hausgeschichte")]).to_string(),
    )
    .unwrap();
    let l = rufen(&q, "projekte_auflisten", json!({})).unwrap();
    // Beide nennen ihren Ordner: Kein Name hängt davon ab, was zuletzt offen war
    let ordner = dir.path().file_name().unwrap().to_string_lossy();
    assert_eq!(
        l["projekte"],
        json!([
            {"projekt": format!("haselbronn ({ordner})"), "vorhanden": true},
            {"projekt": "haselbronn (Kopie)", "vorhanden": true},
            {"projekt": "weg", "vorhanden": false},
        ])
    );
    assert!(
        rufen(
            &q,
            "projekt_uebersicht",
            json!({"projekt": "haselbronn (Kopie)"})
        )
        .is_ok()
    );
    let e = rufen(&q, "projekt_uebersicht", json!({"projekt": "weg"})).unwrap_err();
    assert!(e.contains("nicht mehr da"), "{e}");
}

/// Die App hat das Projekt offen: Die KI liest den gespeicherten Stand, beides geht zugleich.
#[test]
fn projekt_ist_in_der_app_offen() {
    let (dir, mut app) = gemeinsam::haselbronn();
    let q = Quellen {
        zuletzt: Some(dir.path().join("zuletzt.json")),
        ..Default::default()
    };
    assert!(im_dorf(&q, "haus_lesen", json!({"nummer": "102"})).is_ok());
    let vorher = im_dorf(&q, "projekt_uebersicht", json!({})).unwrap();
    let tab = app.projekt_mut().unwrap();
    tab.projekt
        .zaehlung_anlegen("Neu 1900", None, None)
        .unwrap();
    let nachher = im_dorf(&q, "projekt_uebersicht", json!({})).unwrap();
    assert_eq!(
        nachher["zaehlungen"].as_array().unwrap().len(),
        vorher["zaehlungen"].as_array().unwrap().len() + 1
    );
}

/// Das echte Programm, wie ein KI-Programm es startet: kein Fenster, Ende mit der Eingabe.
#[test]
fn echtes_programm() {
    let heim = tempfile::tempdir().unwrap();
    let mut p = Command::new(env!("CARGO_BIN_EXE_hausgeschichte-app"))
        .arg("--mcp")
        .env("HOME", heim.path())
        .env("XDG_CONFIG_HOME", heim.path())
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut ein = p.stdin.take().unwrap();
    ein.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}\n")
        .unwrap();
    drop(ein);
    let aus = p.wait_with_output().unwrap();
    assert!(aus.status.success());
    let a: Value = serde_json::from_slice(&aus.stdout).unwrap();
    assert_eq!(a["result"]["serverInfo"]["title"], "Hausgeschichte");
}

#[test]
fn beispiel_anlegen_und_wiederfinden() {
    let dir = tempfile::tempdir().unwrap();
    let q = Quellen {
        zuletzt: Some(dir.path().join("zuletzt.json")),
        beispiel: vec![dir.path().join("Hausgeschichte")],
        ..Default::default()
    };
    let a = rufen(&q, "beispiel_oeffnen", json!({})).unwrap();
    assert_eq!(a["projekt"], "Beispiel Haselbronn");
    assert_eq!(a["neu_angelegt"], true);
    let vorher = inhalt(&dir.path().join("Hausgeschichte"));
    let u = rufen(&q, "projekt_uebersicht", json!({"projekt": a["projekt"]})).unwrap();
    assert_eq!(u["ki_darf_eintragen"], false);
    let b = rufen(&q, "beispiel_oeffnen", json!({})).unwrap();
    assert_eq!(
        (&b["projekt"], &b["neu_angelegt"]),
        (&a["projekt"], &json!(false))
    );
    assert_eq!(inhalt(&dir.path().join("Hausgeschichte")), vorher);
    // ohne Ordner und Liste entsteht nichts
    assert!(rufen(&Quellen::default(), "beispiel_oeffnen", json!({})).is_err());
}

#[test]
fn personen_vergleichen() {
    let (_d, q) = dorf();
    let v = |a: Value| im_dorf(&q, "personen_vergleichen", a);
    let l = v(json!({"hoechstens": 5})).unwrap();
    assert!(l["insgesamt"].as_u64().unwrap() > 100, "{l}");
    let f = &l["faelle"][0];
    assert!(f["personen"][0]["haeuser"][0]["nummer"].is_string(), "{f}");
    assert!(f["hinweise"][0]["gruende"][0].is_string(), "{f}");
    let ids = f["hinweise"][0]["personen"].clone();

    let g = v(json!({"personen": ids})).unwrap();
    let p = &g["personen"][0];
    assert_eq!(p["person"], ids[0]);
    assert_eq!(p["name"]["passt_zu_den_anderen"], true, "{p}");
    assert!(p["haus"]["werte"][0].is_string(), "{p}");
    assert!(g.get("nicht_dieselbe_person").is_none(), "{g}");

    for liste in ["zusammengefuehrt", "verschieden"] {
        assert_eq!(v(json!({"liste": liste})).unwrap()["insgesamt"], 0);
    }
    for falsch in [
        json!({"personen": [ids[0]]}),
        json!({"personen": [ids[0], ids[0]]}),
        json!({"personen": [ids[0], 999_999]}),
        json!({"personen": ["Georg", "Hans"]}),
        json!({"personen": ids, "liste": "offen"}),
        json!({"liste": "alle"}),
    ] {
        v(falsch).unwrap_err();
    }
}

#[test]
fn umgezogene_quelle_ist_gekennzeichnet() {
    let (dir, mut app) = gemeinsam::haselbronn();
    let q = Quellen {
        zuletzt: Some(dir.path().join("zuletzt.json")),
        ..Default::default()
    };
    let p = app.projekt_mut().unwrap();
    let id = p.quellen[0].id;
    let ziel = dir.path().join("umzug.lesepult");
    p.projekt.quelle_umziehen(id, &ziel).unwrap();
    let u = im_dorf(&q, "projekt_uebersicht", json!({})).unwrap();
    let l = u["quellen"].as_array().unwrap();
    for x in l {
        let da = x["ins_lesepult_umgezogen"].is_string();
        assert_eq!(da, x["quelle"] == id, "{x}");
    }
}

/// Fassung 2026-07-28: keine Begrüßung, jede Anfrage nennt Fassung und Programm.
#[test]
fn ohne_begruessung() {
    let (_d, q) = dorf();
    let meta = |fassung: &str| {
        json!({
            "io.modelcontextprotocol/protocolVersion": fassung,
            "io.modelcontextprotocol/clientInfo": {"name": "neu", "version": "1"},
            "io.modelcontextprotocol/clientCapabilities": {},
        })
    };
    let m = meta("2026-07-28");
    let a = fragen(&q, "server/discover", json!({"_meta": m}));
    let r = &a["result"];
    assert_eq!(r["supportedVersions"], json!(["2026-07-28"]), "{a}");
    assert!(r["capabilities"]["tools"].is_object());
    for methode in ["server/discover", "tools/list"] {
        let r = fragen(&q, methode, json!({"_meta": m}))["result"].clone();
        assert_eq!(r["resultType"], "complete");
        assert!(r["ttlMs"].is_u64() && r["cacheScope"].is_string());
        let wer = &r["_meta"]["io.modelcontextprotocol/serverInfo"];
        assert_eq!(wer["name"], "hausgeschichte");
    }
    let r = fragen(
        &q,
        "tools/call",
        json!({"name": "projekte_auflisten", "arguments": {}, "_meta": m}),
    );
    assert_eq!(r["result"]["resultType"], "complete");
    assert_eq!(*q.programm.borrow(), "neu");

    let code = |methode: &str, p: Value| fragen(&q, methode, p)["error"]["code"].clone();
    let f = fragen(&q, "tools/list", json!({"_meta": meta("2099-01-01")}));
    assert_eq!(f["error"]["code"], -32022);
    assert_eq!(f["error"]["data"]["requested"], "2099-01-01");
    let halb = json!({"io.modelcontextprotocol/protocolVersion": "2026-07-28"});
    assert_eq!(code("tools/list", json!({"_meta": halb})), -32602);
    assert_eq!(code("server/discover", json!({})), -32602);
    for weg in ["ping", "initialize"] {
        assert_eq!(code(weg, json!({"_meta": m})), -32601);
    }
    // die alten Fassungen gehen weiter wie bisher
    let a = fragen(&q, "tools/list", json!({"_meta": {"progressToken": 1}}));
    assert!(a["result"].get("resultType").is_none());
}
