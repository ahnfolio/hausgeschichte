//! Prüfen › Von KI: Freigabe, Durchgänge, Vorschläge.

mod gemeinsam;

use gemeinsam::haselbronn;
use hausgeschichte_app::app::{App, Message, ProjektTab, PruefArt, Workspace};
use hausgeschichte_app::freigabe;
use iced_test::simulator;
use kern::{ErfassteNennung, Erfassung, KiFundstelle, VorschlagInhalt};

fn tab(app: &App) -> &ProjektTab {
    app.projekt().unwrap()
}

/// Ein anderes Programm trägt drei Fundstellen ein und schlägt eine Löschung vor.
fn eingetragen(app: &mut App) -> (i64, Vec<i64>) {
    let mut p = kern::Projekt::oeffnen(&tab(app).pfad).unwrap();
    let d = p
        .durchgang_beginnen("Claude Desktop", "Bürgerbuch, S. 12")
        .unwrap();
    let quelle = tab(app).quellen[0].id;
    let liste: Vec<KiFundstelle> = ["S. 1", "S. 2", "S. 3"]
        .into_iter()
        .map(|a| KiFundstelle {
            erfassung: Erfassung {
                quelle,
                angabe: a.into(),
                haus: "102".into(),
                originaltext: "Eva Neu".into(),
                nennungen: vec![ErfassteNennung {
                    rolle: "Besitzer".into(),
                    vorname: "Eva".into(),
                    nachname: "Neu".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            unsicher: vec![],
        })
        .collect();
    let ids = p
        .ki_fundstellen_eintragen(d, &liste)
        .unwrap()
        .iter()
        .map(|e| e.fundstelle)
        .collect();
    let weg = tab(app).fundstellen[0].id;
    p.vorschlagen(
        d,
        &VorschlagInhalt::FundstelleLoeschen { fundstelle: weg },
        "doppelt",
    )
    .unwrap();
    let _ = app.update(Message::FremdPruefen);
    let _ = app.update(Message::MeldungSchliessen);
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    let _ = app.update(Message::PruefArtWaehlen(PruefArt::Ki));
    (d, ids)
}

#[test]
fn freigabe_ist_aus_und_laesst_sich_schalten() {
    let (d, mut app) = haselbronn();
    let zuletzt = d.path().join("zuletzt.json");
    let pfad = tab(&app).pfad.clone();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    let _ = app.update(Message::PruefArtWaehlen(PruefArt::Ki));
    assert!(!tab(&app).ki_frei);
    let klicken = |app: &mut App| {
        let mut ui = simulator(app.view());
        ui.click("KI darf hier eintragen").unwrap();
        for m in ui.into_messages().collect::<Vec<_>>() {
            let _ = app.update(m);
        }
    };
    klicken(&mut app);
    assert!(tab(&app).ki_frei && freigabe::erlaubt(Some(&zuletzt), &pfad));
    klicken(&mut app);
    assert!(!tab(&app).ki_frei && !freigabe::erlaubt(Some(&zuletzt), &pfad));
}

#[test]
fn durchgang_der_reihe_nach_pruefen() {
    let (_d, mut app) = haselbronn();
    let (nr, ids) = eingetragen(&mut app);
    simulator(app.view()).find("Von KI 4").unwrap();
    let _ = app.update(Message::KiDurchgangPruefen(nr));
    let liste: Vec<i64> = tab(&app).pruef_liste.iter().map(|k| k.id).collect();
    assert_eq!(liste, ids, "nur dieser Durchgang");
    simulator(app.view()).find("KI, ungeprüft").unwrap();
    for _ in &ids {
        let _ = app.update(Message::AlsGeprueft);
    }
    assert!(tab(&app).pruef_liste.is_empty());
    assert_eq!(tab(&app).durchgaenge[0].offen, 0);
    let _ = app.update(Message::PruefArtWaehlen(PruefArt::Fundstellen));
    assert!(!tab(&app).pruef_liste.is_empty(), "wieder alle");
}

#[test]
fn zuruecknehmen_fragt_und_laesst_sich_rueckgaengig_machen() {
    let (_d, mut app) = haselbronn();
    let (nr, ids) = eingetragen(&mut app);
    let _ = app.update(Message::KiDurchgangPruefen(nr));
    let _ = app.update(Message::AlsGeprueft);
    let _ = app.update(Message::PruefArtWaehlen(PruefArt::Ki));
    let da = |app: &App| {
        ids.iter()
            .filter(|id| tab(app).projekt.fundstelle(**id).unwrap().is_some())
            .count()
    };
    let klick = |app: &mut App, name: &str| {
        let mut ui = simulator(app.view());
        ui.click(name).unwrap();
        for m in ui.into_messages().collect::<Vec<_>>() {
            let _ = app.update(m);
        }
    };
    klick(&mut app, "Durchgang zurücknehmen …");
    assert_eq!(da(&app), 3, "erst fragen");
    klick(&mut app, "Zurücknehmen");
    assert_eq!(da(&app), 1, "die geprüfte bleibt");
    assert!(tab(&app).vorschlaege.is_empty());
    let _ = app.update(Message::Rueckgaengig);
    assert_eq!(da(&app), 3);
    assert_eq!(tab(&app).vorschlaege.len(), 1);
    let _ = app.update(Message::KiZuruecknehmen {
        durchgang: nr,
        alles: true,
    });
    assert_eq!(da(&app), 0);
}

#[test]
fn vorschlag_annehmen_ablehnen_und_veraltet() {
    let (_d, mut app) = haselbronn();
    eingetragen(&mut app);
    let v = tab(&app).vorschlaege[0].clone();
    let VorschlagInhalt::FundstelleLoeschen { fundstelle } = v.inhalt else {
        unreachable!()
    };
    let da = |app: &App| tab(app).projekt.fundstelle(fundstelle).unwrap().is_some();
    let _ = app.update(Message::VorschlagAnnehmen(v.id));
    assert!(!da(&app) && tab(&app).vorschlaege.is_empty());
    let _ = app.update(Message::Rueckgaengig);
    assert!(da(&app));
    let _ = app.update(Message::VorschlagAblehnen(v.id));
    assert!(da(&app) && tab(&app).vorschlaege.is_empty());
    let _ = app.update(Message::Rueckgaengig);
    // inzwischen von Hand geändert
    let _ = app.update(Message::FundstelleBearbeiten(fundstelle));
    let _ = app.update(Message::ErfFeld(
        hausgeschichte_app::app::ErfFeld::Bemerkung,
        "anders".into(),
    ));
    let _ = app.update(Message::ErfSpeichern);
    let _ = app.update(Message::VorschlagAnnehmen(v.id));
    assert!(da(&app));
    assert!(app.meldung.clone().unwrap().fehler);
}

#[test]
fn aenderung_der_ki_bestaetigen_und_zuruecknehmen() {
    let (_d, mut app) = haselbronn();
    let klick = |app: &mut App, name: &str| {
        let mut ui = simulator(app.view());
        ui.click(name).unwrap();
        for m in ui.into_messages().collect::<Vec<_>>() {
            let _ = app.update(m);
        }
    };
    let mut p = kern::Projekt::oeffnen(&tab(&app).pfad).unwrap();
    let d = p.durchgang_beginnen("Claude Desktop", "Personen").unwrap();
    let personen = p.personen_suchen("a").unwrap();
    let kennung = |i: usize| p.kennung_der_person(personen[i].id).unwrap().unwrap();
    let paar = VorschlagInhalt::Zusammenfuehren {
        personen: vec![kennung(0), kennung(1)],
    };
    let anzahl = p.zaehler().unwrap().personen;
    p.ki_aendern(d, &paar, "gleicher Beruf").unwrap();
    let _ = app.update(Message::FremdPruefen);
    let _ = app.update(Message::MeldungSchliessen);
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    let _ = app.update(Message::PruefArtWaehlen(PruefArt::Ki));
    let personen = |app: &App| tab(app).projekt.zaehler().unwrap().personen;
    assert_eq!(personen(&app), anzahl - 1, "gilt sofort");
    simulator(app.view()).find("Von KI 1").unwrap();
    simulator(app.view()).find("Von der KI geändert").unwrap();

    klick(&mut app, "Zurücknehmen");
    assert_eq!(personen(&app), anzahl);
    assert!(tab(&app).ki_aenderungen.is_empty());
    let _ = app.update(Message::Rueckgaengig);
    assert_eq!(personen(&app), anzahl - 1);
    klick(&mut app, "Passt");
    assert_eq!(personen(&app), anzahl - 1);
    assert!(tab(&app).ki_aenderungen.is_empty());
    assert_eq!(hausgeschichte_app::ki::offen(tab(&app)), 0);
    assert_eq!(tab(&app).durchgaenge[0].aenderungen, 1);

    // auch Geprüftes lässt sich mit dem Durchgang zurücknehmen
    let _ = app.update(Message::KiZuruecknehmen {
        durchgang: d,
        alles: true,
    });
    assert_eq!(personen(&app), anzahl);
}

#[test]
fn unsicheres_steht_beim_haus_und_zaehlt_nach_dem_pruefen() {
    let (_d, mut app) = haselbronn();
    let mut p = kern::Projekt::oeffnen(&tab(&app).pfad).unwrap();
    let d = p.durchgang_beginnen("Claude Desktop", "S. 12").unwrap();
    let f = KiFundstelle {
        erfassung: Erfassung {
            quelle: tab(&app).quellen[0].id,
            angabe: "S. 12".into(),
            haus: "102".into(),
            originaltext: "Zilla Zott".into(),
            nennungen: vec![ErfassteNennung {
                rolle: "Besitzer".into(),
                vorname: "Zilla".into(),
                nachname: "Zott".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
        unsicher: vec!["Zott oder Zoll".into()],
    };
    p.ki_fundstellen_eintragen(d, &[f]).unwrap();
    let _ = app.update(Message::FremdPruefen);
    let _ = app.update(Message::MeldungSchliessen);
    let _ = app.update(Message::HausOeffnen("102".into()));
    simulator(app.view()).find("unsicher, erst prüfen").unwrap();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    let _ = app.update(Message::KiDurchgangPruefen(d));
    simulator(app.view()).find("KI, unsicher").unwrap();
    simulator(app.view())
        .find("Zählt erst, wenn du es geprüft hast.")
        .unwrap();
    let _ = app.update(Message::AlsGeprueft);
    let _ = app.update(Message::HausOeffnen("102".into()));
    assert!(simulator(app.view()).find("unsicher, erst prüfen").is_err());
}

#[test]
fn ki_verbinden_in_den_einstellungen() {
    use hausgeschichte_app::freigabe::neue_projekte;
    use hausgeschichte_app::verbinden::Orte;
    let (dir, mut app) = gemeinsam::haselbronn();
    let cursor = dir.path().join(".cursor");
    std::fs::create_dir(&cursor).unwrap();
    app.ki_verbinden.orte = Orte {
        daheim: Some(dir.path().into()),
        ..Default::default()
    };
    let _ = app.update(Message::KiEinstellungenZeigen);
    for da in [
        "Cursor",
        "Verbinden",
        "Anderes Programm",
        "Eintrag kopieren",
    ] {
        assert!(iced_test::simulator(app.view()).find(da).is_ok(), "{da}");
    }
    let _ = app.update(Message::KiVerbinden(0, true));
    for da in ["Trennen", "Cursor jetzt neu starten."] {
        assert!(iced_test::simulator(app.view()).find(da).is_ok(), "{da}");
    }
    let datei = cursor.join("mcp.json");
    assert!(std::fs::read_to_string(&datei).unwrap().contains("--mcp"));
    let _ = app.update(Message::KiVerbinden(0, false));
    assert!(!std::fs::read_to_string(&datei).unwrap().contains("--mcp"));
    std::fs::write(&datei, "kaputt").unwrap();
    let _ = app.update(Message::KiVerbinden(0, true));
    assert!(app.ki_verbinden.meldung.as_ref().unwrap().1);
    assert_eq!(std::fs::read_to_string(&datei).unwrap(), "kaputt");

    let z = app.zuletzt_datei.clone();
    assert!(!neue_projekte(z.as_deref()));
    let _ = app.update(Message::KiNeueProjekte(true));
    assert!(neue_projekte(z.as_deref()));
    let _ = app.update(Message::KiNeueProjekte(false));
    assert!(!neue_projekte(z.as_deref()));
}
