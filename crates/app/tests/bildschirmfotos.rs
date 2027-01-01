//! Bildschirmfotos aller Ansichten zum Vergleich mit den Artboards.
//! Von Hand: `cargo test -p hausgeschichte-app --test bildschirmfotos -- --ignored`
//! Ausgabe: `target/bildschirmfotos/*.png`
//! Mit `HAUSGESCHICHTE_ENGLISCH=1` davor: auf Englisch, nach `target/bildschirmfotos-en/`.

mod gemeinsam;

use std::borrow::Cow;
use std::path::PathBuf;

use hausgeschichte_app::app::App;
use hausgeschichte_app::stil;
use iced::Theme;
use iced_test::simulator::Simulator;

fn ordner() -> PathBuf {
    let ziel = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target");
    if std::env::var_os("HAUSGESCHICHTE_ENGLISCH").is_some() {
        ziel.join("bildschirmfotos-en")
    } else {
        ziel.join("bildschirmfotos")
    }
}

pub fn foto(app: &App, name: &str) {
    foto_in(app, name, (1440.0, 900.0));
}

/// Bildschirmfoto in einer bestimmten Fenstergröße.
pub fn foto_in(app: &App, name: &str, groesse: (f32, f32)) {
    foto_beim_ziehen(app, name, groesse, None);
}

/// Bildschirmfoto, während die Maus von der ersten zur zweiten Stelle zieht.
fn foto_beim_ziehen(
    app: &App,
    name: &str,
    groesse: (f32, f32),
    zug: Option<(iced::Point, iced::Point)>,
) {
    use iced::{Event, mouse};
    if std::env::var_os("HAUSGESCHICHTE_ENGLISCH").is_some() {
        sprache::setzen(sprache::Sprache::Englisch);
    }
    let settings = iced::Settings {
        fonts: stil::SCHRIFTEN.iter().map(|f| Cow::Borrowed(*f)).collect(),
        default_font: stil::SANS,
        ..Default::default()
    };
    let mut ui = Simulator::with_size(settings, groesse, app.view());
    if let Some((von, nach)) = zug {
        ui.point_at(von);
        let druck = mouse::Event::ButtonPressed(mouse::Button::Left);
        let _ = ui.simulate([Event::Mouse(druck)]);
        ui.point_at(nach);
        let _ = ui.simulate([Event::Mouse(mouse::Event::CursorMoved { position: nach })]);
    }
    let bild = ui.snapshot(&Theme::Light).unwrap();
    let ziel = ordner().join(name);
    for eintrag in std::fs::read_dir(ordner()).into_iter().flatten().flatten() {
        if eintrag.file_name().to_string_lossy().starts_with(name) {
            let _ = std::fs::remove_file(eintrag.path());
        }
    }
    assert!(bild.matches_image(&ziel).unwrap());
}

#[test]
#[ignore]
fn beispiel() {
    use hausgeschichte_app::app::Message;
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::mit_zuletzt(Some(dir.path().join("z.json")));
    app.beispiel_ordner = vec![dir.path().to_path_buf()];
    foto(&app, "01b-start-beispiel");
    let _ = app.update(Message::BeispielOeffnen);
    foto(&app, "01c-beispiel-offen");
}

#[test]
#[ignore]
fn bildschirmfotos() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::mit_zuletzt(Some(dir.path().join("z.json")));
    foto(&app, "01-start");

    let (_d, mut app) = gemeinsam::haselbronn();
    foto(&app, "02-haeuser-uebersicht");
    let _ = app.update(hausgeschichte_app::app::Message::DateiAnsicht);
    foto(&app, "02b-datei-im-projekt");
    let _ = app.update(hausgeschichte_app::app::Message::ZurueckZumProjekt);
    {
        use hausgeschichte_app::app::{ErfFeld, Message, ZeilenFeld};
        app.haus_oeffnen("102");
        let _ = app.update(Message::FundstelleNeu);
        let _ = app.update(Message::ErfFeld(ErfFeld::Angabe, "S. 7".into()));
        let _ = app.update(Message::ErfZeile(0, ZeilenFeld::Vorname, "Hans".into()));
        let _ = app.update(Message::ErfZeile(0, ZeilenFeld::Nachname, "Kraus".into()));
        let _ = app.update(Message::ErfZeileNeu);
        foto(&app, "02c-fundstelle-neu");
        let _ = app.update(Message::ErfAbbrechen);
        let id = app.projekt().unwrap().haus.as_ref().unwrap().quellen[1].fundstellen[0].id;
        let _ = app.update(Message::FundstelleBearbeiten(id));
        foto(&app, "02d-fundstelle-bearbeiten");
        let _ = app.update(Message::ErfAbbrechen);
        let _ = app.update(Message::AlleHaeuser);
    }
    {
        use hausgeschichte_app::app::Message;
        let liste = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../import-tabelle/tests/daten/steuerliste.csv");
        let _ = app.update(Message::WorkspaceWaehlen(
            hausgeschichte_app::app::Workspace::Quellen,
        ));
        foto(&app, "02g-quellen-werkzeuge");
        let _ = app.update(Message::TabelleGewaehlt(Some(vec![liste])));
        foto(&app, "02h-tabelle-quelle");
        let _ = app.update(Message::ImpWeiter);
        foto(&app, "02e-tabelle-spalten");
        let _ = app.update(Message::ImpWeiter);
        foto(&app, "02f-tabelle-vorschau");
        let _ = app.update(Message::ImpAbbrechen);
        let _ = app.update(Message::MeldungSchliessen);
    }
    {
        use hausgeschichte_app::app::{Message, Workspace};
        let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
        let _ = app.update(Message::PruefenBerichtigen);
        foto(&app, "06b-pruefen-berichtigen");
        let _ = app.update(Message::ErfAbbrechen);
        let _ = app.update(Message::PruefArtWaehlen(
            hausgeschichte_app::app::PruefArt::Namen,
        ));
        foto(&app, "06c-pruefen-namen");
        // Issue #6: Zeitraum je Person, Original eingeblendet
        let f = app.projekt().unwrap().namens_gruppen[0].personen[0].nennungen[0].fundstelle_id;
        let _ = app.update(Message::OriginalUmschalten(f));
        foto(&app, "06f-pruefen-namen-original");
        let _ = app.update(Message::OriginalUmschalten(f));
        let _ = app.update(Message::PruefArtWaehlen(
            hausgeschichte_app::app::PruefArt::Regeln,
        ));
        foto(&app, "06g-pruefen-regeln");
        let _ = app.update(Message::PruefArtWaehlen(
            hausgeschichte_app::app::PruefArt::Arten,
        ));
        let detail = app.projekt().unwrap().pruef_gruppen[0].untergruppen[0]
            .detail
            .clone();
        let _ = app.update(Message::ArtDetailWaehlen(detail));
        foto(&app, "06d-pruefen-nach-art");
        let _ = app.update(Message::ArtWaehlen(kern::pruefarten::ART_VERTAUSCHT.into()));
        foto(&app, "06e-pruefen-nach-art-namen");
        let _ = app.update(Message::PruefArtWaehlen(
            hausgeschichte_app::app::PruefArt::Fundstellen,
        ));
        let _ = app.update(Message::WorkspaceWaehlen(Workspace::Haeuser));
    }
    {
        use hausgeschichte_app::app::{Message, Workspace};
        let _ = app.update(Message::ZaehlungName("Zählung 1817".into()));
        let _ = app.update(Message::ZaehlungAnlegen);
        let p = app.projekt().unwrap();
        let alt = p.zaehlungen[0].id;
        let neu = p
            .zaehlungen
            .iter()
            .find(|z| z.name == "Zählung 1817")
            .unwrap()
            .id;
        let qs: Vec<i64> = p
            .quellen
            .iter()
            .filter(|q| matches!(q.signatur.as_deref(), Some("B VII 4") | Some("B VII 5")))
            .map(|q| q.id)
            .collect();
        for q in qs {
            let _ = app.update(Message::QuelleZaehlung(q, neu));
        }
        let _ = app.update(Message::ZuordnungVorschlagen { alt, neu });
        let _ = app.update(Message::MeldungSchliessen);
        let _ = app.update(Message::WorkspaceWaehlen(Workspace::Quellen));
        let _ = app.update(Message::ZaehlungenZeigen);
        foto(&app, "09-zaehlungen");
        let _ = app.update(Message::ZaehlungWaehlen(neu));
        app.haus_oeffnen("125");
        foto(&app, "10-haus-125-vorschlag");
        // Zuordnung bestätigen: die Folge läuft über beide Zählungen
        let z = app.projekt().unwrap().haus.as_ref().unwrap().zuordnungen[0].id;
        let _ = app.update(Message::ZuordnungSetzen(z, kern::ZuordnungsStatus::Sicher));
        app.haus_oeffnen("125");
        foto(&app, "11-haus-125-fortlaufend");

        // Prüfen › Personen: Gruppen über Häuser nebeneinander, schmal zum Schieben
        use hausgeschichte_app::app::PruefArt;
        let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
        let _ = app.update(Message::PruefArtWaehlen(PruefArt::Personen));
        foto(&app, "12-pruefen-personen");
        let f = app.projekt().unwrap().personen_ansichten[0].haeuser[0].nennungen[0].fundstelle_id;
        let _ = app.update(Message::OriginalUmschalten(f));
        foto(&app, "12e-pruefen-personen-original");
        let _ = app.update(Message::OriginalUmschalten(f));
        let _ = app.update(Message::PersonenFilter(
            hausgeschichte_app::app::PaarFilter::AltJung,
        ));
        foto(&app, "12f-pruefen-personen-alt-jung");
        let _ = app.update(Message::PersonenFilter(
            hausgeschichte_app::app::PaarFilter::Generation,
        ));
        foto(&app, "12c-pruefen-personen-generation");
        let _ = app.update(Message::PersonenFilter(
            hausgeschichte_app::app::PaarFilter::Alle,
        ));
        // zusammenführen: die Herkunft-Leiste zeigt das andere Haus
        let x = app.projekt().unwrap().personen_angehakt();
        // Herkunft der früheren Person: Knopf zu den ähnlichen Personen
        let haus = app.projekt().unwrap().personen_ansichten[0].haeuser[0]
            .haus
            .clone()
            .unwrap();
        let _ = app.update(Message::HausInZaehlung(haus.zaehlung_id, haus.nr.clone()));
        let ereignis =
            app.projekt().unwrap().personen_ansichten[0].haeuser[0].nennungen[0].ereignis_id;
        let _ = app.update(Message::NennungWaehlen(ereignis));
        foto(&app, "13b-herkunft-aehnliche-personen");
        let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
        let _ = app.update(Message::PersonenDieselbe);
        foto(&app, "12d-pruefen-personen-meldung");
        // drei und mehr nebeneinander, dann die Listen mit Entschiedenem
        let viele = (app.projekt().unwrap().personen_sichtbar().iter())
            .position(|g| g.personen.len() > 2)
            .unwrap();
        let _ = app.update(Message::PersonenGehe(viele));
        foto(&app, "12g-pruefen-personen-mehrere");
        foto_in(&app, "12b-pruefen-personen-schmal", (1000.0, 800.0));
        println!(
            "größte Gruppe: {}",
            (app.projekt().unwrap().personen_gruppen.iter())
                .map(|g| g.personen.len())
                .max()
                .unwrap()
        );
        let _ = app.update(Message::PersonenAlleHaken(true));
        foto(&app, "12h-pruefen-personen-alle-angehakt");
        let _ = app.update(Message::PersonenVerschieden);
        let _ = app.update(Message::MeldungSchliessen);
        use hausgeschichte_app::personen::Abschnitt;
        let _ = app.update(Message::PersonenAbschnitt(Abschnitt::Verschieden));
        foto(&app, "12i-pruefen-personen-verschiedene");
        let _ = app.update(Message::PersonenAbschnitt(Abschnitt::Erledigt));
        foto(&app, "12j-pruefen-personen-erledigt");
        let _ = app.update(Message::Rueckgaengig);
        let _ = app.update(Message::PersonenAbschnitt(Abschnitt::Offen));
        let p = app.projekt().unwrap();
        let person = x
            .into_iter()
            .find(|id| p.projekt.person_ansicht(*id).unwrap().is_some())
            .unwrap();
        let haus = p.projekt.person_ansicht(person).unwrap().unwrap().haeuser[0]
            .haus
            .clone()
            .unwrap();
        let _ = app.update(Message::HausInZaehlung(haus.zaehlung_id, haus.nr.clone()));
        let ereignis = app
            .projekt()
            .unwrap()
            .haus
            .as_ref()
            .unwrap()
            .quellen
            .iter()
            .flat_map(|q| &q.fundstellen)
            .flat_map(|f| &f.nennungen)
            .find(|n| n.person_id == person)
            .unwrap()
            .ereignis_id;
        let _ = app.update(Message::NennungWaehlen(ereignis));
        foto(&app, "13-herkunft-auch-genannt-in");
        let _ = app.update(Message::Rueckgaengig);
        let _ = app.update(Message::MeldungSchliessen);
        let _ = app.update(Message::PruefArtWaehlen(PruefArt::Fundstellen));
        let _ = app.update(Message::ZaehlungWaehlen(neu));
        let _ = app.update(Message::WorkspaceWaehlen(Workspace::Haeuser));
    }
    let _ = app.update(hausgeschichte_app::app::Message::HausOeffnen("102".into()));
    foto(&app, "03-haus-102");
    let _ = app.update(hausgeschichte_app::app::Message::HausReiterWaehlen(
        hausgeschichte_app::app::HausReiter::Quellen,
    ));
    foto(&app, "03b-haus-102-nach-quellen");
    let _ = app.update(hausgeschichte_app::app::Message::HausReiterWaehlen(
        hausgeschichte_app::app::HausReiter::Besitzer,
    ));
    let ereignis = app
        .projekt()
        .unwrap()
        .haus
        .as_ref()
        .unwrap()
        .quellen
        .iter()
        .flat_map(|q| &q.fundstellen)
        .flat_map(|f| &f.nennungen)
        .find(|n| n.name() == "Martin Falkner")
        .unwrap()
        .ereignis_id;
    let _ = app.update(hausgeschichte_app::app::Message::NennungWaehlen(ereignis));
    foto(&app, "04-haus-102-herkunft");
    let _ = app.update(hausgeschichte_app::app::Message::WorkspaceWaehlen(
        hausgeschichte_app::app::Workspace::Quellen,
    ));
    let b4 = app.projekt().unwrap().quellen[3].id;
    let _ = app.update(hausgeschichte_app::app::Message::QuelleWaehlen(b4));
    foto(&app, "05-quellen");
    let _ = app.update(hausgeschichte_app::app::Message::WorkspaceWaehlen(
        hausgeschichte_app::app::Workspace::Pruefen,
    ));
    let _ = app.update(hausgeschichte_app::app::Message::PruefenQuelle(Some(b4)));
    let _ = app.update(hausgeschichte_app::app::Message::PruefenWeiter);
    let _ = app.update(hausgeschichte_app::app::Message::GrundWeiter);
    foto(&app, "06-pruefen");
    let _ = app.update(hausgeschichte_app::app::Message::AlleHaeuser);
    let _ = app.update(hausgeschichte_app::app::Message::Suche("Falkner".into()));
    foto(&app, "07-suche");
    let _ = app.update(hausgeschichte_app::app::Message::MenueSchliessen);
    let _ = app.update(hausgeschichte_app::app::Message::WorkspaceWaehlen(
        hausgeschichte_app::app::Workspace::Karte,
    ));
    foto(&app, "08-karte");
    // Issue #6: gemeinsame Besitzer als eine Stufe, „nun“ als Nachfolger ohne Jahr
    let _ = app.update(hausgeschichte_app::app::Message::HausOeffnen("108".into()));
    foto(&app, "15-haus-108-gemeinsame-besitzer");
}

/// Prüfen › Personen mit echten Daten. Nur mit einer Kopie der Projektdatei:
/// `HAUSGESCHICHTE_ECHT=/pfad/zur/kopie.hausgeschichte cargo test -p hausgeschichte-app
/// --test bildschirmfotos echte_daten -- --ignored --nocapture`
#[test]
#[ignore]
fn echte_daten_personen() {
    use hausgeschichte_app::app::{Message, PruefArt, Workspace};
    let Some(pfad) = std::env::var_os("HAUSGESCHICHTE_ECHT") else {
        eprintln!("HAUSGESCHICHTE_ECHT nicht gesetzt");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::mit_zuletzt(Some(dir.path().join("z.json")));
    let _ = app.update(Message::OeffnenGewaehlt(Some(PathBuf::from(pfad))));
    let _ = app.update(Message::MeldungSchliessen);
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    let start = std::time::Instant::now();
    let _ = app.update(Message::PruefArtWaehlen(PruefArt::Personen));
    let p = app.projekt().unwrap();
    println!(
        "{} Gruppen in {:.2} s",
        p.personen_gruppen.len(),
        start.elapsed().as_secs_f32()
    );
    for x in p.personen_sichtbar().iter().take(15) {
        println!(
            "{} ({}×) {} | {}",
            x.staerke(),
            x.haeufigkeit,
            x.personen[0].name,
            x.einschaetzung().map(|e| e.als_text()).unwrap_or_default()
        );
    }
    foto(&app, "20-echt-pruefen-personen");
}

/// Karte: Abgleich nach dem Import, ganzer Plan, gezoomt mit Hover, Handkorrektur.
#[test]
#[ignore]
fn karte() {
    use hausgeschichte_app::app::Message;
    let (_d, mut app) = gemeinsam::haselbronn();
    let _ = app.update(Message::ZaehlungName("Zählung 1817".into()));
    let _ = app.update(Message::ZaehlungAnlegen);
    let p = app.projekt().unwrap();
    let neu = p
        .zaehlungen
        .iter()
        .find(|z| z.name == "Zählung 1817")
        .unwrap()
        .id;
    let qs: Vec<i64> = p
        .quellen
        .iter()
        .filter(|q| matches!(q.signatur.as_deref(), Some("B VII 4") | Some("B VII 5")))
        .map(|q| q.id)
        .collect();
    for q in qs {
        let _ = app.update(Message::QuelleZaehlung(q, neu));
    }
    let svg =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../beispiel/Hausnummernplan 1833.svg");
    let _ = app.update(Message::KarteGewaehlt(Some(svg)));
    let _ = app.update(Message::KarteImpName("Hausnummernplan 1833".into()));
    let _ = app.update(Message::KarteImpJahr("1833".into()));
    let _ = app.update(Message::KarteImpHerkunft(
        "erfunden, für das Beispieldorf".into(),
    ));
    let _ = app.update(Message::KarteImpZaehlung(neu));
    foto(&app, "14a-karte-import");
    let _ = app.update(Message::KarteImpImportieren);
    let _ = app.update(Message::MeldungSchliessen);
    foto(&app, "14b-karte-abgleich");
    let _ = app.update(Message::KarteImpFertig);
    foto(&app, "14c-karte-ganz");
    let flaeche = |app: &App, nr: &str| {
        app.projekt()
            .unwrap()
            .plan
            .as_ref()
            .unwrap()
            .flaechen
            .iter()
            .find(|f| f.nr.as_deref() == Some(nr))
            .unwrap()
            .id
    };
    let id = flaeche(&app, "125");
    let _ = app.update(Message::KarteZeigen(id));
    foto(&app, "14d-karte-gezoomt-hover");
    // Handkorrektur: eine Fläche ohne Haus in der Nähe wählen
    let frei = {
        let p = app.projekt().unwrap();
        let plan = p.plan.as_ref().unwrap();
        let mitte = plan.flaeche(id).unwrap().mitte();
        plan.flaechen
            .iter()
            .filter(|f| f.haus_id.is_none() && f.art == kern::FlaechenArt::Haus)
            .min_by(|a, b| {
                let d = |f: &kern::PlanFlaeche| {
                    let [x, y] = f.mitte();
                    (x - mitte[0]).powi(2) + (y - mitte[1]).powi(2)
                };
                d(a).total_cmp(&d(b))
            })
            .unwrap()
            .id
    };
    let _ = app.update(Message::KarteSchweben(Some(frei)));
    let _ = app.update(Message::KarteKlick(frei));
    let _ = app.update(Message::KarteNummer("161".into()));
    foto(&app, "14e-karte-zuordnen");
    let _ = app.update(Message::KarteSchweben(None));
    let _ = app.update(Message::KarteKlick(id));
    foto(&app, "14f-haus-auf-der-karte");
}

/// Karte bearbeiten:
/// `cargo test -p hausgeschichte-app --test bildschirmfotos zeichnen -- --ignored`
#[test]
#[ignore]
fn zeichnen() {
    use hausgeschichte_app::app::Message;
    use hausgeschichte_app::karte::KartenSicht;
    use hausgeschichte_app::zeichnen::{Griff, Nachricht as N, Werkzeug};
    let (_d, mut app) = gemeinsam::haselbronn();
    let svg =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../beispiel/Hausnummernplan 1833.svg");
    let _ = app.update(Message::KarteGewaehlt(Some(svg)));
    let _ = app.update(Message::KarteImpJahr("1833".into()));
    let _ = app.update(Message::KarteImpImportieren);
    let _ = app.update(Message::KarteImpFertig);
    let _ = app.update(Message::MeldungSchliessen);
    let tu = |app: &mut App, n: N| {
        let _ = app.update(Message::Zeichnen(n));
        assert!(
            app.meldung.is_none(),
            "{}",
            app.meldung.as_ref().unwrap().text
        );
    };
    let sicht = |app: &mut App| {
        let p = app.projekt_mut().unwrap();
        p.karten_sicht = KartenSicht {
            zoom: 3.6,
            mitte: Some([950.0, 385.0]),
        };
    };
    let klick = |app: &mut App, stelle: [f64; 2]| {
        tu(
            app,
            N::Klick {
                stelle,
                radius: 0.5,
                griff: None,
            },
        );
    };
    let ziehen = |app: &mut App, griff: Griff, von: [f64; 2], nach: [f64; 2]| {
        tu(
            app,
            N::Ziehen {
                griff,
                von,
                nach,
                radius: 0.5,
            },
        );
    };
    tu(&mut app, N::Umschalten);
    sicht(&mut app);
    foto(&app, "15a-karte-bearbeiten");
    tu(&mut app, N::Werkzeug(Werkzeug::Strasse));
    for (stelle, breite) in [
        ([380.0, 415.0], 18.0),
        ([560.0, 408.0], 17.0),
        ([700.0, 400.0], 16.0),
        ([865.0, 393.0], 16.0),
        ([932.0, 391.0], 22.0),
        ([998.0, 391.0], 36.0),
        ([1063.0, 391.0], 32.0),
        ([1133.0, 392.0], 18.0),
        ([1420.0, 400.0], 18.0),
    ] {
        app.projekt_mut().unwrap().zeichnen.breite = breite;
        klick(&mut app, stelle);
    }
    tu(&mut app, N::Fertig);
    tu(&mut app, N::Name("Kirchgasse".into()));
    tu(&mut app, N::Speichern);
    tu(&mut app, N::Werkzeug(Werkzeug::Grundstueck));
    let ringe: &[&[[f64; 2]]] = &[
        &[
            [662.0, 294.0],
            [730.0, 291.0],
            [729.0, 389.8],
            [661.0, 393.1],
        ],
        &[
            [730.0, 291.0],
            [790.0, 280.0],
            [867.0, 284.0],
            [865.0, 384.0],
            [729.0, 389.8],
        ],
        &[
            [867.0, 284.0],
            [905.0, 268.0],
            [934.0, 280.0],
            [932.0, 379.0],
            [865.0, 384.0],
        ],
        &[
            [934.0, 280.0],
            [1066.0, 281.0],
            [1065.0, 301.0],
            [1000.0, 301.0],
            [998.0, 372.0],
            [932.0, 379.0],
        ],
        &[
            [1000.0, 301.0],
            [1065.0, 301.0],
            [1063.0, 374.0],
            [998.0, 372.0],
        ],
        &[
            [1066.0, 281.0],
            [1136.0, 281.0],
            [1133.0, 382.0],
            [1063.0, 374.0],
            [1065.0, 301.0],
        ],
        &[
            [1136.0, 281.0],
            [1202.0, 284.0],
            [1200.0, 383.9],
            [1133.0, 382.0],
        ],
        &[
            [661.0, 411.4],
            [730.0, 407.7],
            [728.0, 508.0],
            [697.0, 520.0],
            [659.0, 510.0],
        ],
        &[
            [730.0, 407.7],
            [797.0, 404.9],
            [797.0, 503.0],
            [728.0, 508.0],
        ],
        &[
            [797.0, 404.9],
            [864.0, 402.0],
            [862.0, 480.0],
            [885.0, 482.0],
            [884.0, 500.0],
            [797.0, 503.0],
        ],
        &[
            [864.0, 402.0],
            [930.0, 403.0],
            [928.0, 496.0],
            [884.0, 500.0],
            [885.0, 482.0],
            [862.0, 480.0],
        ],
        &[
            [930.0, 403.0],
            [1000.0, 409.9],
            [1001.0, 470.0],
            [985.0, 494.0],
            [928.0, 496.0],
        ],
        &[
            [1000.0, 409.9],
            [1063.0, 408.0],
            [1063.0, 493.0],
            [985.0, 494.0],
            [1001.0, 470.0],
        ],
        &[
            [1063.0, 408.0],
            [1134.0, 402.0],
            [1133.0, 493.0],
            [1063.0, 493.0],
        ],
    ];
    for ring in ringe {
        for e in *ring {
            klick(&mut app, *e);
        }
        tu(&mut app, N::Fertig);
        tu(&mut app, N::Speichern);
    }
    for e in [[600.0, 298.0], [661.0, 294.0], [661.0, 393.2]] {
        klick(&mut app, e);
    }
    tu(
        &mut app,
        N::Zeiger {
            stelle: Some([640.0, 380.0]),
            radius: 0.5,
        },
    );
    {
        let p = app.projekt_mut().unwrap();
        p.karten_sicht.mitte = Some([760.0, 385.0]);
    }
    foto(&app, "15b-grundstueck-zeichnen");
    tu(&mut app, N::Fertig);
    tu(&mut app, N::Name("Fl.-Nr. 110".into()));
    foto(&app, "15c-grundstueck-angaben");
    tu(&mut app, N::Speichern);
    sicht(&mut app);
    tu(&mut app, N::Werkzeug(Werkzeug::Aendern));
    klick(&mut app, [965.0, 295.0]);
    tu(&mut app, N::Name("Fl.-Nr. 112".into()));
    tu(&mut app, N::Bis("1861".into()));
    tu(&mut app, N::Speichern);
    tu(
        &mut app,
        N::Klick {
            stelle: [1000.0, 301.0],
            radius: 0.5,
            griff: Some(Griff::Ecke(0, 3)),
        },
    );
    foto(&app, "15d-grundstueck-aendern");
    klick(&mut app, [965.0, 391.0]);
    tu(
        &mut app,
        N::Klick {
            stelle: [998.0, 391.0],
            radius: 0.5,
            griff: Some(Griff::Ecke(0, 5)),
        },
    );
    foto(&app, "15e-strasse-aendern");
    klick(&mut app, [968.0, 340.0]);
    let ecke = {
        let p = app.projekt().unwrap();
        let hausgeschichte_app::zeichnen::Ding::Flaeche(id) = p.zeichnen.wahl.unwrap() else {
            panic!()
        };
        p.plan.as_ref().unwrap().flaeche(id).unwrap().ecken()[0][0]
    };
    ziehen(&mut app, Griff::Ecke(0, 0), ecke, [ecke[0], ecke[1] + 8.0]);
    tu(&mut app, N::Losgelassen);
    foto(&app, "15f-haus-aendern");
    foto_in(&app, "15g-karte-bearbeiten-klein", (800.0, 560.0));
    tu(&mut app, N::Umschalten);
    foto(&app, "15h-karte-danach");
    // Karte und Haus nebeneinander, über das Grundstück gewählt
    let grund = |app: &App, nr: &str| {
        let a = app.projekt().unwrap().plan.as_ref().unwrap();
        a.zeichnungen
            .iter()
            .find(|z| z.haeuser.iter().any(|h| h.1 == nr))
            .unwrap()
            .id
    };
    let id = grund(&app, "55 ½");
    let _ = app.update(Message::KarteGrundstueck(id));
    foto(&app, "16a-karte-und-haus-gemeinsam");
    let id = grund(&app, "57");
    let _ = app.update(Message::KarteGrundstueck(id));
    foto(&app, "16b-karte-und-haus");
    foto_in(&app, "16c-karte-und-haus-klein", (800.0, 560.0));
    let ereignis = {
        let h = app.projekt().unwrap().haus.as_ref().unwrap();
        h.quellen[0].fundstellen[0].nennungen[0].ereignis_id
    };
    let _ = app.update(Message::NennungWaehlen(ereignis));
    foto(&app, "16d-karte-und-herkunft");
    // Bereiche verschieben: das Werkzeug unter den Plan ziehen
    use hausgeschichte_app::anordnung::{Bereich, Nachricht as A, Seite};
    use iced::Point;
    let _ = app.update(Message::KarteHausZu);
    tu(&mut app, N::Umschalten);
    let zug = (Point::new(1300.0, 124.0), Point::new(150.0, 700.0));
    foto_beim_ziehen(&app, "17a-bereich-ziehen", (1440.0, 900.0), Some(zug));
    let _ = app.update(Message::Anordnung(A::Stellen {
        bereich: Bereich::Daneben,
        an: Bereich::Liste,
        seite: Seite::Unten,
    }));
    foto(&app, "17b-bereich-verschoben");
    let _ = app.update(Message::Anordnung(A::Menue(Some(Bereich::Mitte))));
    foto(&app, "17c-bereich-menue");
    let _ = app.update(Message::Anordnung(A::Standard));
}

/// Nur die Ansichten zu Gebäuden und Werten:
/// `cargo test -p hausgeschichte-app --test bildschirmfotos gebaeude -- --ignored`
#[test]
#[ignore]
fn bildschirmfotos_gebaeude() {
    use hausgeschichte_app::app::Message;
    let (_d, mut app) = gemeinsam::haselbronn();
    app.haus_oeffnen("102");
    foto_in(&app, "16-haus-102-wertgeschichte", (1440.0, 1500.0));
    let id = app.projekt().unwrap().haus.as_ref().unwrap().quellen[3].fundstellen[0].id;
    let _ = app.update(Message::FundstelleBearbeiten(id));
    let _ = app.update(Message::ErfGebaeudeNeu);
    let _ = app.update(Message::ErfGebaeude(
        4,
        hausgeschichte_app::app::GebaeudeFeld::Art,
        "Holzremise".into(),
    ));
    let _ = app.update(Message::ErfGebaeude(
        4,
        hausgeschichte_app::app::GebaeudeFeld::Wert,
        "ges. 30".into(),
    ));
    foto_in(&app, "17-fundstelle-gebaeude", (1440.0, 1200.0));
}

/// Häuser per Klick setzen, auf dem Plan von 1833 und auf einem Bild:
/// `cargo test -p hausgeschichte-app --test bildschirmfotos setzen -- --ignored`
#[test]
#[ignore]
fn haeuser_setzen() {
    use hausgeschichte_app::app::Message;
    let (d, mut app) = gemeinsam::haselbronn();
    let svg =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../beispiel/Hausnummernplan 1833.svg");
    let _ = app.update(Message::KarteGewaehlt(Some(svg)));
    let _ = app.update(Message::KarteImpName("Hausnummernplan 1833".into()));
    let _ = app.update(Message::KarteImpImportieren);
    let _ = app.update(Message::KarteImpFertig);
    let _ = app.update(Message::MeldungSchliessen);
    let (id, [x, y]) = {
        let plan = app.projekt().unwrap().plan.as_ref().unwrap();
        let f = plan.flaechen.iter().find(|f| f.nr.as_deref() == Some("55"));
        let f = f.unwrap();
        (f.id, f.mitte())
    };
    let _ = app.update(Message::KarteZeigen(id));
    let _ = app.update(Message::KarteSchweben(None));
    // auf dasselbe Haus, dann auf freie Stellen daneben
    let _ = app.update(Message::KarteSetzen("55 ½".into()));
    let _ = app.update(Message::KarteSetzenBei([x, y]));
    let mut frei = Vec::new();
    {
        let plan = app.projekt().unwrap().plan.as_ref().unwrap();
        for i in 0..400 {
            let w = f64::from(i) * 0.7;
            let p = [x + w.cos() * f64::from(i), y + w.sin() * f64::from(i)];
            if plan.flaeche_bei(p[0], p[1]).is_none()
                && frei
                    .iter()
                    .all(|q: &[f64; 2]| (q[0] - p[0]).hypot(q[1] - p[1]) > 70.0)
            {
                frei.push(p);
            }
        }
    }
    for p in frei.iter().take(3) {
        let _ = app.update(Message::KarteSetzenBei(*p));
    }
    foto(&app, "18a-haeuser-setzen");
    let hand = {
        let plan = app.projekt().unwrap().plan.as_ref().unwrap();
        plan.flaechen
            .iter()
            .find(|f| f.nr.as_deref() == Some("55 ½"))
            .unwrap()
            .id
    };
    let _ = app.update(Message::KarteAnwaehlen(hand));
    foto_in(&app, "18b-gesetztes-haus", (1024.0, 700.0));

    // als Scan dient das Foto von eben
    let scan = std::fs::read_dir(ordner())
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.to_string_lossy().contains("18a-haeuser-setzen"))
        .unwrap();
    let kopie = d.path().join("scan.png");
    std::fs::copy(scan, &kopie).unwrap();
    let _ = app.update(Message::KarteGewaehlt(Some(kopie)));
    foto(&app, "18c-scan-import");
    let _ = app.update(Message::KarteImpImportieren);
    let _ = app.update(Message::KarteSetzen("1".into()));
    for i in 0..6 {
        let s = f64::from(i);
        let _ = app.update(Message::KarteSetzenBei([
            400.0 + s * 250.0,
            500.0 + s * 90.0,
        ]));
    }
    foto(&app, "18d-scan-mit-haeusern");
}

/// Knopf und Dialog der Aktualisierung, dazu das Hilfe-Menü.
#[test]
#[ignore]
fn neue_fassung() {
    use hausgeschichte_app::aktualisierung::einstellungen::Fassung;
    use hausgeschichte_app::aktualisierung::{AktualisierungNachricht as N, Phase, quelle};
    use hausgeschichte_app::app::{Menue, Message};
    let (_d, mut app) = gemeinsam::haselbronn();
    let datei = quelle::DATEI.unwrap();
    app.aktualisierung.einstellungen.aktualisierung.gefunden = Some(Fassung {
        version: "99.1.0".into(),
        seite: format!("{}/tag/v99.1.0", quelle::SEITE),
        url: format!("{}/download/v99.1.0/{datei}", quelle::SEITE),
        sha256: "a1".repeat(32),
        groesse: 14_000_000,
    });
    let _ = app.update(Message::MenueUmschalten(Menue::Hilfe));
    foto(&app, "19a-hilfe-menue");
    let _ = app.update(Message::Aktualisierung(N::Zeigen));
    foto(&app, "19b-neue-fassung");
    app.aktualisierung.phase = Phase::Laedt {
        bytes: 6_000_000,
        abbrechen: Default::default(),
    };
    foto(&app, "19c-laedt");
}

/// Start, „Datei“, Einstellungen, Tastenkürzel, Menüs und schmale Fenster.
/// `cargo test -p hausgeschichte-app --test bildschirmfotos aussehen -- --ignored`
#[test]
#[ignore]
fn aussehen() {
    use hausgeschichte_app::app::{Menue, Message, PruefArt, Workspace};
    let (_d, mut app) = gemeinsam::haselbronn();
    let _ = app.update(Message::DateiAnsicht);
    foto(&app, "24a-datei");
    let _ = app.update(Message::ZurueckZumProjekt);
    let _ = app.update(Message::MenueUmschalten(Menue::Workspace));
    foto(&app, "24b-bereiche");
    let _ = app.update(Message::MenueUmschalten(Menue::Ansicht));
    foto_in(&app, "24c-ansicht-schmal", (800.0, 600.0));
    let _ = app.update(Message::MenueSchliessen);
    let _ = app.update(Message::EinstellungenZeigen);
    foto(&app, "24d-einstellungen");
    let _ = app.update(Message::TastenkuerzelZeigen);
    foto(&app, "24e-tastenkuerzel");
    let _ = app.update(Message::DialogSchliessen);
    for ws in Workspace::ALLE {
        let _ = app.update(Message::WorkspaceWaehlen(ws));
        for breite in [800.0, 1024.0] {
            foto_in(&app, &format!("24f-{ws:?}-{breite}"), (breite, 600.0));
        }
    }
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    for art in [
        PruefArt::Arten,
        PruefArt::Namen,
        PruefArt::Personen,
        PruefArt::Familien,
        PruefArt::Regeln,
        PruefArt::Ki,
        PruefArt::Lesepult,
    ] {
        let _ = app.update(Message::PruefArtWaehlen(art));
        foto_in(&app, &format!("24h-{art:?}-800"), (800.0, 600.0));
    }
    let _ = app.update(Message::TabWaehlen(0));
    foto(&app, "24g-start");
}

/// Prüfen › Von KI: Durchgang, Vorschläge, Rückfrage und das Kennzeichen im Haus.
#[test]
#[ignore]
fn von_ki() {
    use hausgeschichte_app::app::{Message, PruefArt, Workspace};
    use kern::{ErfassteNennung, Erfassung, KiFundstelle, VorschlagInhalt};
    let (_d, mut app) = gemeinsam::haselbronn();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    let _ = app.update(Message::PruefArtWaehlen(PruefArt::Ki));
    foto(&app, "20a-von-ki-leer");
    let _ = app.update(Message::KiFreigeben(true));
    let tab = app.projekt().unwrap();
    let mut p = kern::Projekt::oeffnen(&tab.pfad).unwrap();
    let d = p
        .durchgang_beginnen("Claude Desktop", "Bürgerbuch 1820 bis 1830, S. 12 bis 19")
        .unwrap();
    let quelle = tab.quellen[0].id;
    let liste: Vec<KiFundstelle> = (12..20)
        .map(|i| KiFundstelle {
            erfassung: Erfassung {
                quelle,
                angabe: format!("S. {i}"),
                haus: "102".into(),
                originaltext: "Eva Neu, Wittib".into(),
                nennungen: vec![ErfassteNennung {
                    rolle: "Besitzer".into(),
                    vorname: "Eva".into(),
                    nachname: "Neu".into(),
                    jahr: Some(1810 + i),
                    ..Default::default()
                }],
                ..Default::default()
            },
            unsicher: if i > 16 {
                vec!["Neu oder Neun".into()]
            } else {
                Vec::new()
            },
        })
        .collect();
    let e = p.ki_fundstellen_eintragen(d, &liste).unwrap();
    p.als_geprueft(e[0].fundstelle).unwrap();
    let personen = p.personen_suchen("a").unwrap();
    let k = |i: usize| p.kennung_der_person(personen[i].id).unwrap().unwrap();
    let paar = VorschlagInhalt::Zusammenfuehren {
        personen: vec![k(0), k(1)],
    };
    let anderes = VorschlagInhalt::Zusammenfuehren {
        personen: vec![k(2), k(3)],
    };
    p.vorschlagen(d, &paar, "gleicher Beruf, 1819 Umzug laut S. 14")
        .unwrap();
    p.ki_aendern(d, &anderes, "in beiden Quellen Müller, Umzug 1822")
        .unwrap();
    let f = tab.fundstellen[0].id;
    let mut neu = p.erfassung_von(f).unwrap().unwrap();
    neu.bemerkung = "am Rand: verkauft".into();
    neu.angabe.push('a');
    p.vorschlagen(
        d,
        &VorschlagInhalt::FundstelleAendern {
            fundstelle: f,
            neu: Box::new(neu),
        },
        "steht so in der Vorlage",
    )
    .unwrap();
    let _ = app.update(Message::FremdPruefen);
    let _ = app.update(Message::MeldungSchliessen);
    foto(&app, "20b-von-ki");
    foto_in(&app, "20b-von-ki-lang", (1280.0, 1700.0));
    foto_in(&app, "20c-von-ki-klein", (900.0, 600.0));
    let _ = app.update(Message::KiDurchgangPruefen(d));
    foto(&app, "20d-pruefen");
    let _ = app.update(Message::PruefArtWaehlen(PruefArt::Ki));
    let v: Vec<i64> = app
        .projekt()
        .unwrap()
        .vorschlaege
        .iter()
        .map(|v| v.id)
        .collect();
    for id in v {
        let _ = app.update(Message::VorschlagAblehnen(id));
    }
    let _ = app.update(Message::KiZuruecknehmenFragen(Some(d)));
    foto(&app, "20e-zuruecknehmen");
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Haeuser));
    let _ = app.update(Message::HausOeffnen("102".into()));
    foto(&app, "20f-haus");
}

/// `cargo test -p hausgeschichte-app --test bildschirmfotos aus_dem_lesepult -- --ignored`
#[test]
#[ignore]
fn aus_dem_lesepult() {
    use hausgeschichte_app::app::{Message, PruefArt, Workspace};
    use hausgeschichte_app::lesepult::{self, Nachricht};
    use serde_json::{Value, json};
    let k = |n: u32| format!("{n:032x}");
    let (_d, mut app) = gemeinsam::haselbronn();
    let (ziel, pfad) = {
        let p = app.projekt().unwrap();
        (p.projekt.projekt_kennung().unwrap(), p.pfad.clone())
    };
    let person = |n: u32, rolle: &str, vorname: &str, name: &str, beruf: Option<&str>| {
        json!({
            "kennung": k(n), "rolle": rolle, "rolle_art": rolle, "vorname": vorname, "name": name,
            "geschrieben": format!("{vorname} {name}"), "beruf": beruf, "stand": null,
            "herkunftsort": null, "wohnt": "ja", "vater": null, "mutter": null,
            "erschlossen": [], "namenshilfe": false, "pruefen": [],
        })
    };
    let mut kind = person(1, "hauptperson", "Eva", "Beispiel", None);
    kind["vater"] = json!(k(2));
    kind["mutter"] = json!(k(3));
    let personen = vec![
        kind,
        person(2, "vater", "Michael", "Beispiel", Some("Müller")),
        person(3, "mutter", "Anna", "Beispiel", None),
    ];
    let mut inhalt = json!({
        "herkunft": k(77), "ziel": ziel, "titel": "Haselbronn, Kirchenbücher", "umfang": null,
        "nicht_gelesen": [], "zaehlungen": [{ "name": "Hausnummern", "von": null, "bis": null }],
        "baende": [{ "band": "V", "von": 1808, "bis": 1811 }],
        "eintraege": [{
            "kennung": k(1001), "band": "V", "seite": "SAM_9001", "zeilen": [4, 5],
            "art": "Taufe", "datum": "1808-03-01",
            "haus": { "nummer": "102", "vermutet": true, "grund": "Michael Beispiel wohnt 1808 dort",
                      "zaehlung": "Hausnummern", "zaehlung_vermutet": false },
            "pruefen": [], "ungeklaert": [], "personen": personen,
        }],
        "ehepaare": [[k(2), k(3)]], "menschen": [], "verschieden": [],
    });
    let schreiben = |nummer: u32, inhalt: &Value| {
        let datei = pfad.with_file_name(format!(
            "{}.{}.aufbereitung.json",
            pfad.file_stem().unwrap().to_string_lossy(),
            &k(77)[..8]
        ));
        let text = json!({
            "format": "lesepult-aufbereitung/1", "nummer": nummer,
            "erzeugt": "2027-01-10T14:05:00",
            "pruefsumme": kern::lesepult::pruefsumme(inhalt), "inhalt": inhalt,
        });
        std::fs::write(datei, format!("{text}{}", " ".repeat(nummer as usize))).unwrap();
    };
    let takt = |app: &mut App| {
        for (projekt, datei) in lesepult::auftraege(app) {
            let _ = app.update(lesepult::gelesen(projekt, datei, false));
        }
        let _ = app.update(Message::FremdPruefen);
    };
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    let _ = app.update(Message::PruefArtWaehlen(PruefArt::Lesepult));
    foto(&app, "21a-lesepult-leer");
    schreiben(1, &inhalt);
    takt(&mut app);
    let _ = app.update(Message::MeldungSchliessen);
    foto(&app, "21b-lesepult-bereit");
    let summe = app.projekt().unwrap().lesepult.angebote[0]
        .uebergabe
        .pruefsumme
        .clone();
    let _ = app.update(Message::Lesepult(Nachricht::Ansehen(summe)));
    foto(&app, "21c-lesepult-vorschau");
    let _ = app.update(Message::Lesepult(Nachricht::Einlesen));
    foto(&app, "21d-lesepult-eingelesen");
    // hier und dort anders geändert: eine Frage
    let p = app.projekt_mut().unwrap();
    let q = p.quellen.iter().find(|q| q.aus_lesepult).unwrap().id;
    let f = p.projekt.fundstellen_der_quelle(q, false).unwrap()[0].id;
    let mut e = p.projekt.erfassung_von(f).unwrap().unwrap();
    e.nennungen[1].beruf = "Bäcker".into();
    p.aendern("Beruf ändern", |pr| pr.fundstelle_speichern(Some(f), &e))
        .unwrap();
    inhalt["eintraege"][0]["personen"][1]["beruf"] = json!("Metzger");
    schreiben(2, &inhalt);
    takt(&mut app);
    let _ = app.update(Message::MeldungSchliessen);
    foto(&app, "21e-lesepult-frage");
    foto_in(&app, "21f-lesepult-frage-klein", (900.0, 600.0));
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Haeuser));
    let _ = app.update(Message::HausOeffnen("102".into()));
    foto(&app, "21g-lesepult-haus");
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    let _ = app.update(Message::PruefArtWaehlen(PruefArt::Familien));
    foto(&app, "21h-familiennamen");
}

/// `cargo test -p hausgeschichte-app --test bildschirmfotos brandkataster_aus -- --ignored`
#[test]
#[ignore]
fn brandkataster_aus_dem_lesepult() {
    use hausgeschichte_app::app::{Message, Workspace};
    let (_d, mut app) = gemeinsam::haselbronn();
    let i = gemeinsam::brandkataster(&app.projekt().unwrap().projekt.projekt_kennung().unwrap());
    let u: kern::lesepult::Uebergabe = {
        let datei = _d.path().join("x.aufbereitung.json");
        let text = serde_json::json!({
            "format": "lesepult-aufbereitung/2", "nummer": 1, "erzeugt": "2027-01-10T14:05:00",
            "pruefsumme": kern::lesepult::pruefsumme(&i), "inhalt": i,
        });
        std::fs::write(&datei, text.to_string()).unwrap();
        kern::lesepult::lesen(&datei).unwrap()
    };
    let p = app.projekt_mut().unwrap();
    let z = p.projekt.lesepult_vorschau(&u).unwrap().zuordnung();
    p.aendern("Einlesen", |pr| pr.lesepult_uebernehmen(&u, Some(&z)))
        .unwrap();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Haeuser));
    let _ = app.update(Message::HausOeffnen("102".into()));
    foto_in(&app, "23a-brandkataster-haus", (1440.0, 1100.0));
    let (n, f) = {
        let h = app.projekt().unwrap().haus.as_ref().unwrap();
        let mut f = h.quellen.iter().flat_map(|q| &q.fundstellen);
        let f = f.find(|f| f.zaehlt() && f.lesepult.is_some()).unwrap();
        (f.nennungen[1].ereignis_id, f.id)
    };
    let _ = app.update(Message::NennungWaehlen(n));
    foto_in(&app, "23b-brandkataster-herkunft", (1440.0, 1100.0));
    let _ = app.update(Message::HerkunftSchliessen);
    let _ = app.update(Message::FundstelleBearbeiten(f));
    foto_in(&app, "23c-brandkataster-maske", (1440.0, 1400.0));
}

/// `cargo test -p hausgeschichte-app --test bildschirmfotos quelle_umgezogen -- --ignored`
#[test]
#[ignore]
fn quelle_umgezogen() {
    use hausgeschichte_app::app::{Message, PruefArt, Workspace};
    use kern::lesepult::{Aenderung, Rueckgabe};
    let (d, mut app) = gemeinsam::haselbronn();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Quellen));
    let q = app.projekt().unwrap().quellen[0].id;
    let _ = app.update(Message::QuelleWaehlen(q));
    foto(&app, "22a-quelle-umziehen");
    let ziel = Some(d.path().join("B VII 1"));
    let _ = app.update(Message::Lesepult(
        hausgeschichte_app::lesepult::Nachricht::UmziehenNach(q, ziel),
    ));
    foto(&app, "22d-quelle-umgezogen");
    let _ = app.update(Message::MeldungSchliessen);
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    let _ = app.update(Message::PruefArtWaehlen(PruefArt::Lesepult));
    let zeile = |feld, alt: &str, neu: &str, anzahl| Aenderung {
        feld,
        alt: alt.into(),
        neu: neu.into(),
        anzahl,
        wo: (anzahl == 1).then(|| "Nr. 102, fortl. Nr. 50".into()),
    };
    let uebergabe: kern::lesepult::Uebergabe = serde_json::from_value(serde_json::json!({
        "nummer": 1, "erzeugt": "2026-12-27T15:00:00Z", "pruefsumme": "",
        "inhalt": {
            "herkunft": "", "ziel": null, "titel": "Brandkataster", "umfang": null,
            "nicht_gelesen": [], "zaehlungen": [], "baende": [], "eintraege": [],
            "ehepaare": [], "menschen": [], "verschieden": [],
        },
    }))
    .unwrap();
    app.projekt_mut().unwrap().lesepult.rueckgabe = Some((
        std::sync::Arc::new(uebergabe),
        Rueckgabe {
            titel: "Brandkataster B VII 1".into(),
            aenderungen: vec![
                zeile("Vorname", "Gg.", "Georg", 14),
                zeile("Vorname", "Joh.", "Johann", 9),
                zeile("Datum", "1805", "1806", 3),
                zeile("Beruf", "Schuhm.", "Schuhmacher", 1),
                zeile("Gebäude", "Scheune", "Stadel", 1),
                zeile("Wert", "1.400 fl.", "1.600 fl.", 1),
                zeile("Zur Person davor", "", "gemeinsam", 1),
            ],
            behalten: vec![sprache::trf!(
                "Beruf von Adam Rein: hier „{}“, im Lesepult „{}“",
                "Occupation of Adam Rein: here “{}”, in Lesepult “{}”",
                "Müller",
                "Bäcker"
            )],
            offen: 2,
            alles: true,
            umgeordnet: 1,
            neue_personen: 1,
            neue_gebaeude: 2,
            fehlen_dort: 1,
        },
    ));
    foto(&app, "22b-rueckgabe");
    foto_in(&app, "22c-rueckgabe-klein", (900.0, 600.0));
}

/// Die Hausansicht mit allen Reitern, groß, mit Herkunft und neben der Karte.
#[test]
#[ignore]
fn hausansicht() {
    use hausgeschichte_app::app::*;
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::mit_zuletzt(Some(dir.path().join("z.json")));
    app.beispiel_ordner = vec![dir.path().to_path_buf()];
    let _ = app.update(Message::BeispielOeffnen);
    let _ = app.update(Message::MeldungSchliessen);
    for nr in ["42", "102"] {
        app.haus_oeffnen(nr);
        foto(&app, &format!("20-haus-{nr}-frage"));
        let p = app.projekt().unwrap();
        for z in p
            .haus
            .as_ref()
            .unwrap()
            .zuordnungen
            .iter()
            .map(|z| z.id)
            .collect::<Vec<_>>()
        {
            let _ = app.update(Message::ZuordnungSetzen(z, kern::ZuordnungsStatus::Sicher));
        }
        app.haus_oeffnen(nr);
        for (r, n) in [
            (HausReiter::Werte, "werte"),
            (HausReiter::Quellen, "quellen"),
            (HausReiter::Besitzer, "besitzer"),
        ] {
            let _ = app.update(Message::HausReiterWaehlen(r));
            foto(&app, &format!("20-haus-{nr}-{n}"));
        }
        let e = app
            .projekt()
            .unwrap()
            .haus
            .as_ref()
            .unwrap()
            .besitzerfolge();
        let e = e.iter().find(|b| !b.gesichert).unwrap_or(&e[0]).belege[0].ereignis_id;
        let _ = app.update(Message::NennungWaehlen(e));
        foto(&app, &format!("20-haus-{nr}-herkunft"));
        foto_in(
            &app,
            &format!("20-haus-{nr}-herkunft-klein"),
            (1024.0, 700.0),
        );
        let _ = app.update(Message::HerkunftSchliessen);
        let _ = app.update(Message::WorkspaceWaehlen(Workspace::Karte));
        let _ = app.update(Message::KarteHaus(nr.into()));
        for (r, n) in [
            (HausReiter::Werte, "werte"),
            (HausReiter::Quellen, "quellen"),
            (HausReiter::Besitzer, "besitzer"),
        ] {
            let _ = app.update(Message::HausReiterWaehlen(r));
            foto(&app, &format!("20-haus-{nr}-karte-{n}"));
        }
        let _ = app.update(Message::NennungWaehlen(e));
        foto(&app, &format!("20-haus-{nr}-karte-herkunft"));
        let _ = app.update(Message::KarteHausZu);
        let _ = app.update(Message::WorkspaceWaehlen(Workspace::Haeuser));
    }
}
