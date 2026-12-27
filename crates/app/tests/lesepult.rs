//! Übergaben aus dem Lesepult: einlesen, von selbst übernehmen, fragen, zurücknehmen.

mod gemeinsam;

use std::path::{Path, PathBuf};

use gemeinsam::haselbronn;
use hausgeschichte_app::app::{App, ErfFeld, Message, ProjektTab, PruefArt, Tab, Workspace};
use hausgeschichte_app::lesepult::{self, Dateizustand, Nachricht};
use iced_test::simulator;
use kern::lesepult::{Antwort, pruefsumme};
use serde_json::{Value, json};

const H: &str = "3f2a91c04d5e4b7f8a6c1d2e3f405162";

fn k(n: u32) -> String {
    format!("{n:032x}")
}

fn tab(app: &App) -> &ProjektTab {
    app.projekt().unwrap()
}

fn klick(app: &mut App, n: Nachricht) {
    let _ = app.update(Message::Lesepult(n));
}

fn meldung(app: &App) -> &str {
    app.meldung.as_ref().map_or("", |m| m.text.as_str())
}

fn person(n: u32, rolle: &str, vorname: &str) -> Value {
    json!({
        "kennung": k(n), "rolle": rolle, "rolle_art": rolle, "vorname": vorname,
        "name": "Beispiel", "geschrieben": format!("{vorname} Beispiel"), "beruf": null,
        "stand": null, "herkunftsort": null, "wohnt": "ja", "vater": null, "mutter": null,
        "erschlossen": [], "namenshilfe": false, "pruefen": [],
    })
}

/// Eine Taufe in Haus 114 mit Kind und Vater.
fn inhalt(ziel: &str) -> Value {
    let mut kind = person(1, "hauptperson", "Eva");
    kind["vater"] = json!(k(2));
    let mut vater = person(2, "vater", "Michael");
    vater["beruf"] = json!("Müller");
    json!({
        "herkunft": H, "ziel": ziel, "titel": "Musterdorf, Kirchenbücher", "umfang": null,
        "nicht_gelesen": [], "zaehlungen": [{ "name": "Hausnummern", "von": null, "bis": null }],
        "baende": [{ "band": "V", "von": 1808, "bis": 1811 }],
        "eintraege": [{
            "kennung": k(1001), "band": "V", "seite": "SAM_9001", "zeilen": [4, 5],
            "art": "Taufe", "datum": "1808-03-01",
            "haus": { "nummer": "114", "vermutet": true, "grund": "Michael Beispiel wohnt 1808 dort",
                      "zaehlung": "Hausnummern", "zaehlung_vermutet": false },
            "pruefen": [{ "feld": "haus", "grund": "Hausnummer unsicher" }],
            "ungeklaert": [], "personen": [kind, vater],
        }],
        "ehepaare": [], "menschen": [], "verschieden": [],
    })
}

/// Legt die Übergabe neben die Projektdatei, wie es das Lesepult tut.
fn schreiben(projekt: &Path, nummer: i64, inhalt: &Value) -> PathBuf {
    let stamm = projekt.file_stem().unwrap().to_string_lossy();
    let pfad = projekt.with_file_name(format!("{stamm}.{}.aufbereitung.json", &H[..8]));
    let text = json!({
        "format": "lesepult-aufbereitung/1", "nummer": nummer, "erzeugt": "2027-01-10T14:05:00",
        "pruefsumme": pruefsumme(inhalt), "inhalt": inhalt,
    });
    // andere Länge, damit auch zwei Fassungen derselben Sekunde auffallen
    std::fs::write(&pfad, format!("{text}{}", " ".repeat(nummer as usize))).unwrap();
    pfad
}

/// Ein Takt samt dem Lesen, das sonst nebenher läuft.
fn takt(app: &mut App) {
    for (projekt, datei) in lesepult::auftraege(app) {
        let _ = app.update(lesepult::gelesen(projekt, datei, false));
    }
    let _ = app.update(Message::FremdPruefen);
}

fn ziel(app: &App) -> String {
    tab(app).projekt.projekt_kennung().unwrap()
}

/// Das Projekt mit einer eingelesenen Übergabe.
fn eingelesen() -> (tempfile::TempDir, App, Value) {
    let (dir, mut app) = haselbronn();
    let i = inhalt(&ziel(&app));
    schreiben(&tab(&app).pfad.clone(), 1, &i);
    takt(&mut app);
    let summe = tab(&app).lesepult.angebote[0].uebergabe.pruefsumme.clone();
    klick(&mut app, Nachricht::Ansehen(summe));
    klick(&mut app, Nachricht::Einlesen);
    assert!(
        meldung(&app).contains("1 neuer Eintrag"),
        "{}",
        meldung(&app)
    );
    (dir, app, i)
}

fn seite(app: &App) -> Option<String> {
    let p = tab(app);
    let q = p.quellen.iter().find(|q| q.aus_lesepult)?;
    let f = p.projekt.fundstellen_der_quelle(q.id, false).unwrap();
    f.first().map(|f| f.angabe.clone())
}

#[test]
fn erstes_mal_nur_nach_der_vorschau() {
    let (_dir, mut app) = haselbronn();
    let i = inhalt(&ziel(&app));
    schreiben(&tab(&app).pfad.clone(), 1, &i);
    takt(&mut app);
    assert!(seite(&app).is_none(), "nichts ohne Vorschau");
    assert!(meldung(&app).contains("liegt zum Einlesen bereit"));
    let _ = app.update(Message::MeldungSchliessen);
    takt(&mut app);
    assert_eq!(meldung(&app), "", "nur einmal melden");
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    let _ = app.update(Message::PruefArtWaehlen(PruefArt::Lesepult));
    {
        let mut ui = simulator(app.view());
        ui.find("Musterdorf, Kirchenbücher").unwrap();
        ui.click("Ansehen …").unwrap();
        for m in ui.into_messages().collect::<Vec<_>>() {
            let _ = app.update(m);
        }
    }
    {
        let mut ui = simulator(app.view());
        ui.find(format!("„Musterdorf, Kirchenbücher“ nach „{}“", tab(&app).name).as_str())
            .unwrap();
        ui.click("Einlesen").unwrap();
        for m in ui.into_messages().collect::<Vec<_>>() {
            let _ = app.update(m);
        }
    }
    assert_eq!(seite(&app).as_deref(), Some("SAM_9001, Z. 4–5"));
    assert_eq!(tab(&app).lesepult.offen(), 0);
    let kopien = std::fs::read_dir(tab(&app).pfad.parent().unwrap())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains("vor-lesepult"))
        .count();
    assert_eq!(kopien, 1);
}

#[test]
fn vorschau_warnt_bei_quelle_mit_eigenen_fundstellen() {
    let (_dir, mut app) = haselbronn();
    let i = inhalt(&ziel(&app));
    schreiben(&tab(&app).pfad.clone(), 1, &i);
    takt(&mut app);
    let summe = tab(&app).lesepult.angebote[0].uebergabe.pruefsumme.clone();
    klick(&mut app, Nachricht::Ansehen(summe));
    let q = tab(&app).quellen[0].clone();
    klick(&mut app, Nachricht::Quelle("V".into(), Some(q.id)));
    let mut ui = simulator(app.view());
    ui.find(
        format!(
            "„{}“ hat schon {} Fundstellen von hier. Sind es dieselben Einträge, stehen ihre Angaben danach doppelt da. Ersetzt wird nichts.",
            q.titel, q.fundstellen
        )
        .as_str(),
    )
    .unwrap();
}

#[test]
fn spaeteres_von_selbst_und_rueckgaengig_haelt_an() {
    let (_dir, mut app, mut i) = eingelesen();
    i["eintraege"][0]["seite"] = json!("SAM_9002");
    let pfad = tab(&app).pfad.clone();
    schreiben(&pfad, 2, &i);
    takt(&mut app);
    assert_eq!(seite(&app).as_deref(), Some("SAM_9002, Z. 4–5"));
    assert!(
        meldung(&app).ends_with("1 geänderter aus dem Lesepult übernommen."),
        "{}",
        meldung(&app)
    );
    let _ = app.update(Message::Rueckgaengig);
    assert_eq!(seite(&app).as_deref(), Some("SAM_9001, Z. 4–5"));
    assert!(!tab(&app).lesepult.projekte[0].automatisch);
    takt(&mut app);
    takt(&mut app);
    assert_eq!(
        seite(&app).as_deref(),
        Some("SAM_9001, Z. 4–5"),
        "kommt nicht wieder"
    );
    // wartet jetzt auf den Menschen
    let summe = tab(&app).lesepult.angebote[0].uebergabe.pruefsumme.clone();
    klick(&mut app, Nachricht::Uebernehmen(summe));
    assert_eq!(seite(&app).as_deref(), Some("SAM_9002, Z. 4–5"));
    // eingeschaltet geht es wieder von selbst
    klick(&mut app, Nachricht::Schalter(H.into(), true));
    i["eintraege"][0]["seite"] = json!("SAM_9003");
    schreiben(&pfad, 3, &i);
    takt(&mut app);
    assert_eq!(seite(&app).as_deref(), Some("SAM_9003, Z. 4–5"));
}

#[test]
fn erstes_einlesen_zuruecknehmen() {
    let (_dir, mut app, _) = eingelesen();
    let _ = app.update(Message::Rueckgaengig);
    assert_eq!(seite(&app), None);
    takt(&mut app);
    assert_eq!(seite(&app), None);
    assert_eq!(tab(&app).lesepult.angebote.len(), 1);
}

#[test]
fn wartet_bei_offener_maske() {
    let (_dir, mut app, mut i) = eingelesen();
    let _ = app.update(Message::FundstelleNeu);
    let _ = app.update(Message::ErfFeld(ErfFeld::Haus, "7".into()));
    i["eintraege"][0]["seite"] = json!("SAM_9002");
    schreiben(&tab(&app).pfad.clone(), 2, &i);
    takt(&mut app);
    assert_eq!(seite(&app).as_deref(), Some("SAM_9001, Z. 4–5"));
    assert_eq!(tab(&app).erfassung.as_ref().unwrap().haus, "7");
    let _ = app.update(Message::ErfAbbrechen);
    takt(&mut app);
    assert_eq!(seite(&app).as_deref(), Some("SAM_9002, Z. 4–5"));
}

#[test]
fn unvollstaendige_datei_wird_spaeter_gemeldet() {
    let (_dir, mut app, mut i) = eingelesen();
    let pfad = tab(&app).pfad.clone();
    i["eintraege"][0]["seite"] = json!("SAM_9002");
    let datei = schreiben(&pfad, 2, &i);
    let ganz = std::fs::read(&datei).unwrap();
    std::fs::write(&datei, &ganz[..ganz.len() / 2]).unwrap();
    let _ = app.update(Message::MeldungSchliessen);
    let sofort = |app: &mut App| {
        let Some(Tab::Projekt(p)) = app.tabs.get_mut(1) else {
            panic!()
        };
        for d in p.lesepult.dateien.values_mut() {
            if let Dateizustand::Warten(ab) = &mut d.zustand {
                *ab = std::time::Instant::now();
            }
        }
    };
    takt(&mut app);
    takt(&mut app);
    assert_eq!(meldung(&app), "");
    sofort(&mut app);
    takt(&mut app);
    assert_eq!(meldung(&app), "", "zweiter Versuch");
    sofort(&mut app);
    takt(&mut app);
    assert!(meldung(&app).contains("unvollständig"), "{}", meldung(&app));
    let _ = app.update(Message::MeldungSchliessen);
    takt(&mut app);
    assert_eq!(meldung(&app), "", "nur einmal");
    std::fs::write(&datei, &ganz).unwrap();
    takt(&mut app);
    assert_eq!(seite(&app).as_deref(), Some("SAM_9002, Z. 4–5"));
}

/// Zwei Dörfer im selben Ordner, beide offen: Jede Übergabe landet nur bei ihrem.
#[test]
fn zwei_doerfer() {
    let (_dir, mut app, mut i) = eingelesen();
    let erstes = tab(&app).pfad.clone();
    let zweites = erstes.with_file_name("Musterdorf.hausgeschichte");
    let _ = app.update(Message::NeuesProjektGewaehlt(Some(zweites.clone())));
    assert_eq!(tab(&app).name, "Musterdorf");
    // eine Änderung fürs hintere Dorf, während das vordere zu sehen ist
    i["eintraege"][0]["seite"] = json!("SAM_9002");
    schreiben(&erstes, 2, &i);
    takt(&mut app);
    assert_eq!(seite(&app), None, "vorn ändert sich nichts");
    assert!(
        !meldung(&app).starts_with("Musterdorf"),
        "{}",
        meldung(&app)
    );
    let _ = app.update(Message::TabWaehlen(1));
    assert_eq!(seite(&app).as_deref(), Some("SAM_9002, Z. 4–5"));
    let _ = app.update(Message::TabWaehlen(2));
    // die Datei des einen Dorfs von Hand im anderen gewählt: abgelehnt
    let datei = kern::lesepult::uebergabedateien(&erstes).remove(0);
    let _ = app.update(lesepult::gelesen(zweites, datei, true));
    assert!(
        meldung(&app).contains("für eine andere Projektdatei"),
        "{}",
        meldung(&app)
    );
    assert_eq!(seite(&app), None);
}

#[test]
fn frage_beantworten() {
    let (_dir, mut app, mut i) = eingelesen();
    let id = {
        let p = tab(&app);
        let q = p.quellen.iter().find(|q| q.aus_lesepult).unwrap().id;
        p.projekt.fundstellen_der_quelle(q, false).unwrap()[0].id
    };
    let _ = app.update(Message::FundstelleBearbeiten(id));
    let _ = app.update(Message::ErfFeld(ErfFeld::Haus, "115".into()));
    let _ = app.update(Message::ErfSpeichern);
    i["eintraege"][0]["haus"]["nummer"] = json!("116");
    schreiben(&tab(&app).pfad.clone(), 2, &i);
    takt(&mut app);
    assert!(meldung(&app).contains("1 Frage"), "{}", meldung(&app));
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    let _ = app.update(Message::PruefArtWaehlen(PruefArt::Lesepult));
    {
        let mut ui = simulator(app.view());
        ui.find("Haus 116 (Hausnummern)").unwrap();
        ui.find("Hier behalten").unwrap();
    }
    let frage = tab(&app).lesepult.fragen[0].id;
    klick(&mut app, Nachricht::Antworten(frage, Antwort::Lesepult));
    let f = tab(&app).projekt.fundstelle(id).unwrap().unwrap();
    assert_eq!(f.haus.as_deref(), Some("116"));
    assert!(tab(&app).lesepult.fragen.is_empty());
}

#[test]
fn haus_zeigt_kirchenbuecher_getrennt_von_der_besitzerfolge() {
    let (_dir, mut app, _) = eingelesen();
    let _ = app.update(Message::HausOeffnen("114".into()));
    let h = tab(&app).haus.clone().unwrap();
    assert!(
        !h.besitzerfolge()
            .iter()
            .any(|b| format!("{b:?}").contains("Beispiel"))
    );
    let kind = h
        .quellen
        .iter()
        .flat_map(|q| &q.fundstellen)
        .find(|f| f.lesepult.is_some())
        .unwrap()
        .nennungen[0]
        .ereignis_id;
    {
        let mut ui = simulator(app.view());
        for t in [
            "Genannt in Kirchenbüchern",
            "Eva Beispiel",
            "Vater, Müller",
            "Haus erschlossen: Michael Beispiel wohnt 1808 dort",
            "offen im Lesepult",
        ] {
            ui.find(t).unwrap_or_else(|_| panic!("{t}"));
        }
    }
    let _ = app.update(Message::NennungWaehlen(kind));
    let mut ui = simulator(app.view());
    ui.find("Genannt als").unwrap();
    ui.find("1. März 1808").unwrap();
    ui.find("Vater").unwrap();
}

#[test]
fn entfernen_mit_rueckfrage() {
    let (_dir, mut app, _) = eingelesen();
    klick(&mut app, Nachricht::EntfernenFragen(Some(H.into())));
    {
        let mut ui = simulator(app.view());
        ui.find("„Musterdorf, Kirchenbücher“ wieder entfernen?")
            .unwrap();
    }
    klick(&mut app, Nachricht::Entfernen(H.into()));
    assert_eq!(seite(&app), None);
    takt(&mut app);
    assert_eq!(seite(&app), None, "wird nur wieder angeboten");
    let _ = app.update(Message::Rueckgaengig);
    assert_eq!(seite(&app).as_deref(), Some("SAM_9001, Z. 4–5"));
}

#[test]
fn ki_programme_erkennen_eintraege_aus_dem_lesepult() {
    use hausgeschichte_app::mcp::{Quellen, antwort};
    let (dir, app, _) = eingelesen();
    let fundstelle = {
        let p = tab(&app);
        let q = p.quellen.iter().find(|q| q.aus_lesepult).unwrap().id;
        p.projekt.fundstellen_der_quelle(q, false).unwrap()[0].id
    };
    let person = tab(&app)
        .projekt
        .fundstelle(fundstelle)
        .unwrap()
        .unwrap()
        .nennungen[0]
        .person_id;
    drop(app);
    let q = Quellen {
        zuletzt: Some(dir.path().join("zuletzt.json")),
        ..Default::default()
    };
    let rufen = |name: &str, mut a: Value| -> Value {
        a["projekt"] = json!("haselbronn");
        let m = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                       "params": {"name": name, "arguments": a}});
        let r = antwort(&q, m.to_string().as_bytes()).unwrap();
        let text = r["result"]["content"][0]["text"].as_str().unwrap();
        assert_ne!(r["result"]["isError"], true, "{text}");
        serde_json::from_str(text).unwrap()
    };
    let f = rufen("fundstelle_lesen", json!({"fundstelle": fundstelle}));
    assert_eq!(f["aus_lesepult"]["art"], "Taufe");
    assert_eq!(f["aus_lesepult"]["haus_vermutet"], true);
    assert_eq!(f["nennungen"][0]["aus_lesepult"]["wohnt_im_haus"], true);
    let h = rufen("haus_lesen", json!({"nummer": "114"}));
    let hier = h["fundstellen"].as_array().unwrap();
    let hier = hier.iter().find(|x| x["fundstelle"] == fundstelle).unwrap();
    assert_eq!(hier["aus_lesepult"]["haus_vermutet"], true);
    let p = rufen("person_lesen", json!({"person": person}));
    assert_eq!(p["haeuser"][0]["nennungen"][0]["haus_vermutet"], true);
    let u = rufen("projekt_uebersicht", json!({}));
    let quellen = u["quellen"].as_array().unwrap();
    let von_dort = quellen.iter().filter(|x| x["aus_lesepult"] == true).count();
    assert_eq!(von_dort, 1);
}

#[test]
fn quelle_ausleihen_und_geklaert_zuruecknehmen() {
    let (dir, mut app) = haselbronn();
    let q = tab(&app)
        .quellen
        .iter()
        .find(|q| q.fundstellen > 0)
        .unwrap()
        .clone();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Quellen));
    let _ = app.update(Message::QuelleWaehlen(q.id));
    simulator(app.view()).find("Im Lesepult klären …").unwrap();
    klick(
        &mut app,
        Nachricht::AusleihenNach(q.id, Some(dir.path().join("B. VII 1"))),
    );
    let datei = dir.path().join("B. VII 1.lesepult");
    assert!(datei.exists(), "{}", meldung(&app));
    // was im Lesepult geklärt wird, trägt die mitgegebene Kennung
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&datei).unwrap()).unwrap();
    let kennungen: Value = {
        let f = zip
            .by_name("Abschrift/_aufbereitung/kennungen.json")
            .unwrap();
        serde_json::from_reader(f).unwrap()
    };
    // erster Eintrag der ersten Seite, samt seinem Text
    let (seite, eintraege) = kennungen["seiten"]
        .as_object()
        .unwrap()
        .iter()
        .next()
        .unwrap();
    let blatt: Value = {
        let f = zip.by_name(&format!("Abschrift/{seite}")).unwrap();
        serde_json::from_reader(f).unwrap()
    };
    let geschrieben = &blatt["eintraege"][0];
    let e = &eintraege[geschrieben["id"].as_str().unwrap()];
    let mut person = person(1, "Besitzer", "Geklärt");
    person["kennung"] = e["nennungen"][0]["kennung"].clone();
    person["name"] = geschrieben["personen"][0]["name"].clone();
    person["beruf"] = json!("Marktschiffer");
    let mut i = inhalt(&ziel(&app));
    i["herkunft"] = kennungen["herkunft"].clone();
    i["eintraege"][0]["kennung"] = e["kennung"].clone();
    i["eintraege"][0]["personen"] = json!([person]);
    schreiben(&tab(&app).pfad.clone(), 1, &i);
    let quellen = tab(&app).quellen.len();
    takt(&mut app);
    assert!(meldung(&app).contains("zurück"), "{}", meldung(&app));
    let summe = tab(&app).lesepult.angebote[0].uebergabe.pruefsumme.clone();
    klick(&mut app, Nachricht::Ansehen(summe));
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    let _ = app.update(Message::PruefArtWaehlen(PruefArt::Lesepult));
    {
        let mut ui = simulator(app.view());
        ui.find("Geklärt").unwrap();
        ui.click("Übernehmen").unwrap();
        for m in ui.into_messages().collect::<Vec<_>>() {
            let _ = app.update(m);
        }
    }
    assert!(
        meldung(&app).contains("2 geklärte Angaben"),
        "{}",
        meldung(&app)
    );
    let geklaert = |app: &App| {
        let p = tab(app);
        let alle = p.projekt.fundstellen_der_quelle(q.id, false).unwrap();
        alle.iter()
            .flat_map(|f| p.projekt.fundstelle(f.id).unwrap().unwrap().nennungen)
            .filter(|n| n.vorname == "Geklärt")
            .count()
    };
    assert_eq!(geklaert(&app), 1);
    assert_eq!(tab(&app).quellen.len(), quellen, "keine neue Quelle");
    assert_eq!(tab(&app).lesepult.offen(), 0);
    let _ = app.update(Message::Rueckgaengig);
    assert_eq!(geklaert(&app), 0);
}
