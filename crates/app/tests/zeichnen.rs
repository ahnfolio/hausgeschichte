//! Karte bearbeiten: Grundstücke, Straßen und Häuser zeichnen, ändern, mit Jahren.

mod gemeinsam;

use gemeinsam::haselbronn;
use hausgeschichte_app::app::{App, Message, Workspace};
use hausgeschichte_app::karte::Abbildung;
use hausgeschichte_app::zeichnen::{Ding, Ebene, Griff, Nachricht as N, Werkzeug};
use iced::{Event, Point, Size, keyboard, mouse};
use iced_test::simulator;
use kern::karte::form::Punkt;
use kern::{PlanAnsicht, Zeichnung};

fn tu(app: &mut App, n: N) {
    let _ = app.update(Message::Zeichnen(n));
}

fn klick_text(app: &mut App, text: &str) {
    let n: Vec<Message> = {
        let mut ui = simulator(app.view());
        ui.click(text).unwrap_or_else(|e| panic!("{text}: {e:?}"));
        ui.into_messages().collect()
    };
    for m in n {
        let _ = app.update(m);
    }
}

fn da(app: &App, text: &str) -> bool {
    simulator(app.view()).find(text).is_ok()
}

/// Kleiner Plan im Beispieldorf: Häuser 55, 56 und 57 nebeneinander, darunter ein Bach.
const PLAN: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 300">
  <path d="M40 60 h40 v40 h-40 z" fill="#ff5555"/><text x="52" y="84" style="font-size:12px">55</text>
  <path d="M140 60 h40 v40 h-40 z" fill="#ff5555"/><text x="152" y="84" style="font-size:12px">56</text>
  <path d="M240 60 h40 v40 h-40 z" fill="#ff5555"/><text x="252" y="84" style="font-size:12px">57</text>
  <path d="M0 260 h400 v20 h-400 z" fill="#78b3b3"/>
</svg>"##;

fn mit_karte() -> (tempfile::TempDir, App) {
    let (d, mut app) = haselbronn();
    let pfad = d.path().join("Plan.svg");
    std::fs::write(&pfad, PLAN).unwrap();
    let _ = app.update(Message::KarteGewaehlt(Some(pfad)));
    let _ = app.update(Message::KarteImpImportieren);
    let _ = app.update(Message::KarteImpFertig);
    let _ = app.update(Message::MeldungSchliessen);
    klick_text(&mut app, "Karte bearbeiten");
    assert!(app.projekt().unwrap().zeichnen.offen);
    (d, app)
}

fn plan(app: &App) -> &PlanAnsicht {
    app.projekt().unwrap().plan.as_ref().unwrap()
}

fn klick(app: &mut App, stelle: Punkt) {
    tu(
        app,
        N::Klick {
            stelle,
            radius: 3.0,
            griff: None,
        },
    );
}

fn ziehen(app: &mut App, griff: Griff, von: Punkt, nach: Punkt) {
    for t in [0.5, 1.0] {
        let nach = [
            von[0] + (nach[0] - von[0]) * t,
            von[1] + (nach[1] - von[1]) * t,
        ];
        tu(
            app,
            N::Ziehen {
                griff,
                von,
                nach,
                radius: 3.0,
            },
        );
    }
    tu(app, N::Losgelassen);
}

fn grundstueck(app: &mut App, ecken: &[Punkt]) {
    tu(app, N::Werkzeug(Werkzeug::Grundstueck));
    for e in ecken {
        klick(app, *e);
    }
    klick(app, ecken[0]);
}

const UM_55: [Punkt; 5] = [
    [20.0, 40.0],
    [100.0, 40.0],
    [110.0, 80.0],
    [100.0, 120.0],
    [20.0, 120.0],
];

fn erste(app: &App) -> &Zeichnung {
    &plan(app).zeichnungen[0]
}

fn meldung(app: &App) -> &str {
    app.meldung.as_ref().map_or("", |m| m.text.as_str())
}

#[test]
fn grundstueck_zeichnen_mit_haus_und_jahren() {
    let (_d, mut app) = mit_karte();
    grundstueck(&mut app, &UM_55);
    let z = &app.projekt().unwrap().zeichnen;
    assert!(z.fertig);
    assert_eq!(z.felder.haeuser, "55", "das Haus darin ist vorgeschlagen");
    assert!(
        plan(&app).zeichnungen.is_empty(),
        "erst der Mensch speichert"
    );
    tu(&mut app, N::Name("Fl.-Nr. 112".into()));
    tu(&mut app, N::Bis("18x".into()));
    klick_text(&mut app, "Speichern");
    assert!(meldung(&app).contains("kein Jahr"));
    tu(&mut app, N::Bis("1861".into()));
    klick_text(&mut app, "Speichern");
    let g = erste(&app);
    assert_eq!(g.punkte, UM_55);
    assert_eq!(g.haeuser[0].1, "55");
    assert_eq!((g.von, g.bis), (None, Some(1861)));
    assert_eq!(
        app.projekt().unwrap().rueckgaengig_text(),
        Some("Grundstück zeichnen")
    );
    // gleich das nächste, das Werkzeug bleibt
    assert_eq!(
        app.projekt().unwrap().zeichnen.werkzeug,
        Werkzeug::Grundstueck
    );

    // Stand im Jahr
    tu(&mut app, N::Werkzeug(Werkzeug::Aendern));
    let id = erste(&app).id;
    klick(&mut app, [30.0, 110.0]);
    assert_eq!(
        app.projekt().unwrap().zeichnen.wahl,
        Some(Ding::Zeichnung(id))
    );
    assert!(da(&app, "Grundstück ändern"));
    assert!(da(&app, "zu 55 · Fl.-Nr. 112"), "in der Liste aufgeklappt");
    tu(&mut app, N::Jahr("1861".into()));
    assert_eq!(app.projekt().unwrap().zeichnen.wahl, None);
    klick(&mut app, [30.0, 110.0]);
    assert_eq!(
        app.projekt().unwrap().zeichnen.wahl,
        None,
        "1861 gilt es nicht mehr"
    );
    tu(&mut app, N::Jahr("1860".into()));
    klick(&mut app, [30.0, 110.0]);
    assert_eq!(
        app.projekt().unwrap().zeichnen.wahl,
        Some(Ding::Zeichnung(id))
    );
}

#[test]
fn rueckgaengig_und_esc_beim_zeichnen() {
    let (_d, mut app) = mit_karte();
    let vorher = app.projekt().unwrap().rueckgaengig_text().map(String::from);
    tu(&mut app, N::Werkzeug(Werkzeug::Grundstueck));
    for e in &UM_55[..3] {
        klick(&mut app, *e);
    }
    let _ = app.update(Message::Rueckgaengig);
    let p = app.projekt().unwrap();
    assert_eq!(p.zeichnen.entwurf.len(), 2);
    assert_eq!(p.rueckgaengig_text().map(String::from), vorher);
    let _ = app.update(Message::MenueSchliessen);
    assert!(app.projekt().unwrap().zeichnen.entwurf.is_empty());
    assert!(
        app.projekt().unwrap().zeichnen.offen,
        "Esc bleibt im Bearbeiten"
    );
    // danach gilt Strg+Z wieder dem Gespeicherten
    grundstueck(&mut app, &UM_55);
    tu(&mut app, N::Speichern);
    let _ = app.update(Message::Rueckgaengig);
    assert!(plan(&app).zeichnungen.is_empty());
}

#[test]
fn ecken_ziehen_einrasten_und_loeschen() {
    let (_d, mut app) = mit_karte();
    grundstueck(&mut app, &UM_55);
    tu(&mut app, N::Speichern);
    // der Nachbar rastet an zwei Ecken ein
    grundstueck(
        &mut app,
        &[
            [101.0, 41.0],
            [200.0, 40.0],
            [200.0, 120.0],
            [101.0, 119.0],
            [111.0, 80.0],
        ],
    );
    assert_eq!(app.projekt().unwrap().zeichnen.felder.haeuser, "56");
    tu(&mut app, N::Speichern);
    let nachbar = &plan(&app).zeichnungen[1];
    for e in &UM_55[1..4] {
        assert!(nachbar.punkte.contains(e), "{e:?}");
    }

    tu(&mut app, N::Werkzeug(Werkzeug::Aendern));
    klick(&mut app, [30.0, 110.0]);
    ziehen(&mut app, Griff::Ecke(0, 2), [110.0, 80.0], [125.0, 85.0]);
    for z in &plan(&app).zeichnungen {
        assert!(z.punkte.contains(&[125.0, 85.0]), "beide teilen die Ecke");
    }
    assert_eq!(app.projekt().unwrap().zeichnen.ecke, Some((0, 2)));
    assert!(simulator(app.view()).find("Ecke löschen").is_ok());
    // eine neue Ecke aus der Mitte einer Kante
    ziehen(&mut app, Griff::Kante(0, 4), [20.0, 80.0], [10.0, 80.0]);
    assert_eq!(erste(&app).punkte.len(), 6);
    tu(&mut app, N::EckeLoeschen);
    assert_eq!(erste(&app).punkte.len(), 5);
    // Eine Ziehbewegung, die nicht geht, ändert nichts
    let vorher = erste(&app).punkte.clone();
    ziehen(&mut app, Griff::Ecke(0, 0), [20.0, 40.0], [180.0, 110.0]);
    assert!(meldung(&app).contains("kreuzen"), "{}", meldung(&app));
    assert_eq!(erste(&app).punkte, vorher);
}

#[test]
fn strasse_mit_wechselnder_breite() {
    let (_d, mut app) = mit_karte();
    tu(&mut app, N::Werkzeug(Werkzeug::Strasse));
    klick(&mut app, [20.0, 180.0]);
    tu(&mut app, N::Breite(2.0));
    klick(&mut app, [200.0, 190.0]);
    klick(&mut app, [380.0, 180.0]);
    klick(&mut app, [381.0, 181.0]);
    assert!(
        app.projekt().unwrap().zeichnen.fertig,
        "Klick auf den letzten Punkt"
    );
    tu(&mut app, N::Name("Kirchgasse".into()));
    klick_text(&mut app, "Speichern");
    let s = erste(&app);
    assert_eq!(s.breiten.len(), 3);
    assert!((s.breiten[1] - 2.0 * s.breiten[0]).abs() < 1e-9);

    tu(&mut app, N::Werkzeug(Werkzeug::Aendern));
    klick(&mut app, [200.0, 190.0]);
    let vorher = erste(&app).breiten[1];
    ziehen(
        &mut app,
        Griff::Breite(1, 1.0),
        [200.0, 200.0],
        [200.0, 205.0],
    );
    let s = erste(&app);
    assert!(
        (s.breiten[1] - vorher - 10.0).abs() < 0.2,
        "{:?}",
        s.breiten
    );
    klick_text(&mut app, "Überall so breit");
    let b = &erste(&app).breiten;
    assert!(b[0] == b[1] && b[1] == b[2]);
    tu(&mut app, N::Loeschen);
    assert!(plan(&app).zeichnungen.is_empty());
}

#[test]
fn haus_aendern_und_wieder_wie_im_plan() {
    let (_d, mut app) = mit_karte();
    klick(&mut app, [260.0, 90.0]);
    let id = plan(&app)
        .flaechen
        .iter()
        .find(|f| f.nr.as_deref() == Some("57"))
        .unwrap()
        .id;
    assert_eq!(
        app.projekt().unwrap().zeichnen.wahl,
        Some(Ding::Flaeche(id))
    );
    let vorher = plan(&app).flaeche(id).unwrap().clone();
    ziehen(&mut app, Griff::Ecke(0, 1), [280.0, 60.0], [300.0, 50.0]);
    assert!(plan(&app).flaeche(id).unwrap().enthaelt(290.0, 60.0));
    ziehen(&mut app, Griff::Ganz, [260.0, 90.0], [270.0, 95.0]);
    assert!(plan(&app).flaeche(id).unwrap().enthaelt(302.0, 62.0));
    klick_text(&mut app, "Wieder wie im Plan");
    assert_eq!(plan(&app).flaeche(id).unwrap(), &vorher);

    // Angaben: ungespeichert Getipptes geht beim Weiterklicken nicht verloren
    tu(&mut app, N::Name("Schule".into()));
    klick(&mut app, [60.0, 90.0]);
    assert_eq!(
        plan(&app).flaeche(id).unwrap().name.as_deref(),
        Some("Schule")
    );
    tu(&mut app, N::Haeuser("999".into()));
    klick(&mut app, [260.0, 90.0]);
    assert!(meldung(&app).contains("999"));
    assert_ne!(
        app.projekt().unwrap().zeichnen.wahl,
        Some(Ding::Flaeche(id))
    );
    let _ = app.update(Message::MenueSchliessen);
    // „Haus ansehen“ führt zum Haus
    klick(&mut app, [260.0, 90.0]);
    klick_text(&mut app, "Haus ansehen");
    let p = app.projekt().unwrap();
    assert_eq!(p.workspace, Workspace::Haeuser);
    assert_eq!(p.haus.as_ref().unwrap().nr, "57");
}

#[test]
fn haus_zeichnen_und_von_der_karte_nehmen() {
    let (_d, mut app) = mit_karte();
    let _ = app.update(Message::KarteSetzen("58".into()));
    let _ = app.update(Message::KarteSetzenBei([330.0, 80.0]));
    let _ = app.update(Message::KarteSetzenEnde);
    tu(&mut app, N::Werkzeug(Werkzeug::Haus));
    for e in [[310.0, 60.0], [350.0, 60.0], [350.0, 100.0], [310.0, 100.0]] {
        klick(&mut app, e);
    }
    tu(&mut app, N::Fertig);
    assert_eq!(app.projekt().unwrap().zeichnen.felder.haeuser, "58");
    tu(&mut app, N::Speichern);
    let f: Vec<_> = plan(&app)
        .flaechen
        .iter()
        .filter(|f| f.nr.as_deref() == Some("58"))
        .collect();
    assert_eq!(f.len(), 1);
    assert!(f[0].gezeichnet);
    tu(&mut app, N::Werkzeug(Werkzeug::Aendern));
    klick(&mut app, [330.0, 90.0]);
    klick_text(&mut app, "Von der Karte nehmen");
    assert!(
        plan(&app)
            .flaechen
            .iter()
            .all(|f| f.nr.as_deref() != Some("58"))
    );
}

#[test]
fn ebenen_ausblenden_und_beenden() {
    let (_d, mut app) = mit_karte();
    klick(&mut app, [100.0, 270.0]);
    assert!(da(&app, "Wasser ändern"));
    tu(&mut app, N::Auge(Ebene::Wasser));
    klick(&mut app, [100.0, 270.0]);
    assert_eq!(app.projekt().unwrap().zeichnen.wahl, None);
    klick_text(&mut app, "Bearbeiten beenden");
    let z = &app.projekt().unwrap().zeichnen;
    assert!(!z.offen && z.zeigt(Ebene::Wasser));
    assert!(da(&app, "Legende"));
}

#[test]
fn fremde_aenderung_beim_ziehen() {
    let (_d, mut app) = mit_karte();
    klick(&mut app, [260.0, 90.0]);
    let Some(Ding::Flaeche(id)) = app.projekt().unwrap().zeichnen.wahl else {
        panic!()
    };
    tu(
        &mut app,
        N::Ziehen {
            griff: Griff::Ecke(0, 1),
            von: [280.0, 60.0],
            nach: [300.0, 50.0],
            radius: 3.0,
        },
    );
    // Ein anderes Programm nimmt das Haus inzwischen von der Karte
    let pfad = app.projekt().unwrap().pfad.clone();
    let mut fremd = kern::Projekt::oeffnen(&pfad).unwrap();
    fremd.flaeche_loeschen(id).unwrap();
    drop(fremd);
    tu(&mut app, N::Losgelassen);
    assert!(app.meldung.as_ref().unwrap().fehler);
    assert!(plan(&app).flaeche(id).is_none());
    assert_eq!(app.projekt().unwrap().zeichnen.wahl, None);
}

/// Was die Karte zu diesen Mausbewegungen meldet, Stellen in Plankoordinaten.
fn nachrichten(app: &App, schritte: &[(Punkt, &str)]) -> Vec<Message> {
    let groesse = Size::new(1200.0, 800.0);
    let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), groesse, app.view());
    let feld = ui
        .find(hausgeschichte_app::karte::kartenflaeche())
        .unwrap()
        .bounds();
    let a = Abbildung::neu(
        plan(app).rahmen,
        app.projekt().unwrap().karten_sicht,
        feld.size(),
    );
    for (p, was) in schritte {
        let q = a.zu_schirm(*p);
        let position = Point::new(feld.x + q.x, feld.y + q.y);
        ui.point_at(position);
        let mut e = vec![Event::Mouse(mouse::Event::CursorMoved { position })];
        match *was {
            "druck" => e.push(Event::Mouse(mouse::Event::ButtonPressed(
                mouse::Button::Left,
            ))),
            "los" => e.push(Event::Mouse(mouse::Event::ButtonReleased(
                mouse::Button::Left,
            ))),
            "umschalt" => e.push(Event::Keyboard(keyboard::Event::ModifiersChanged(
                keyboard::Modifiers::SHIFT,
            ))),
            "rad" => e.push(Event::Mouse(mouse::Event::WheelScrolled {
                delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
            })),
            _ => {}
        }
        let _ = ui.simulate(e);
    }
    ui.into_messages().collect()
}

/// Mit der Maus: Der Canvas findet Griffe, unterscheidet Klick und Ziehen.
#[test]
fn mit_der_maus() {
    let (_d, mut app) = mit_karte();
    klick(&mut app, [260.0, 90.0]);
    let n = nachrichten(
        &app,
        &[
            ([280.0, 60.0], "druck"),
            ([290.0, 55.0], ""),
            ([300.0, 50.0], "los"),
        ],
    );
    assert!(matches!(
        n[0],
        Message::Zeichnen(N::Ziehen {
            griff: Griff::Ecke(0, 1),
            ..
        })
    ));
    assert!(matches!(n.last(), Some(Message::Zeichnen(N::Losgelassen))));
    for m in n {
        let _ = app.update(m);
    }
    // auf freier Stelle: Ziehen verschiebt die Karte und wählt nichts ab
    let n = nachrichten(&app, &[([200.0, 200.0], "druck"), ([150.0, 200.0], "los")]);
    assert!(
        n.iter().all(|m| matches!(m, Message::KarteVerschieben(_))),
        "{n:?}"
    );
    assert!(!n.is_empty());
    let n = nachrichten(&app, &[([60.0, 90.0], "druck"), ([60.0, 90.0], "los")]);
    assert!(
        matches!(&n[..], [Message::Zeichnen(N::Klick { griff: None, .. })]),
        "{n:?}"
    );
}

#[test]
fn klick_auf_das_grundstueck_zeigt_sein_haus() {
    let (_d, mut app) = mit_karte();
    grundstueck(&mut app, &UM_55);
    tu(&mut app, N::Bis("1861".into()));
    tu(&mut app, N::Speichern);
    klick_text(&mut app, "Bearbeiten beenden");
    // neben dem Haus, aber auf seinem Grundstück
    let n = nachrichten(&app, &[([30.0, 50.0], "druck"), ([30.0, 50.0], "los")]);
    assert!(
        n.iter().any(|m| matches!(m, Message::KarteGrundstueck(_))),
        "{n:?}"
    );
    for m in n {
        let _ = app.update(m);
    }
    let p = app.projekt().unwrap();
    assert_eq!(p.workspace, Workspace::Karte);
    assert_eq!(p.haus_neben_der_karte().unwrap().nr, "55");
    assert!(da(&app, "Grundstück: bis 1861"));
    // Esc schließt das Haus, nicht die Karte
    let _ = app.update(Message::MenueSchliessen);
    assert!(app.projekt().unwrap().haus_neben_der_karte().is_none());
    assert!(da(&app, "Legende"));
}

#[test]
fn erste_ecke_zieht_an() {
    let (_d, mut app) = mit_karte();
    let zeiger = |app: &mut App, stelle: Punkt| {
        let stelle = Some(stelle);
        tu(
            app,
            N::Zeiger {
                stelle,
                radius: 3.0,
            },
        );
        let z = &app.projekt().unwrap().zeichnen;
        (z.zeiger.unwrap(), z.schliesst())
    };
    tu(&mut app, N::Werkzeug(Werkzeug::Grundstueck));
    klick(&mut app, UM_55[0]);
    klick(&mut app, UM_55[1]);
    let daneben = [24.0, 42.0];
    assert_eq!(zeiger(&mut app, daneben), (daneben, false), "zwei Ecken");
    klick(&mut app, UM_55[3]);
    assert_eq!(zeiger(&mut app, daneben), (UM_55[0], true));
    assert_eq!(zeiger(&mut app, [27.0, 42.0]), ([27.0, 42.0], false));
    // Klick, wo der Zeiger hängt, schließt ohne weitere Ecke
    klick(&mut app, daneben);
    let z = &app.projekt().unwrap().zeichnen;
    assert!(z.fertig);
    assert_eq!(z.entwurf.len(), 3);
}

#[test]
fn erste_ecke_laesst_fremden_ecken_den_vortritt() {
    let (_d, mut app) = mit_karte();
    tu(&mut app, N::Werkzeug(Werkzeug::Grundstueck));
    // 4 neben der Hausecke bei 40/60
    for e in [[36.0, 60.0], [10.0, 20.0], [90.0, 20.0]] {
        klick(&mut app, e);
    }
    klick(&mut app, [40.5, 60.0]);
    let z = &app.projekt().unwrap().zeichnen;
    assert!(!z.fertig);
    assert_eq!(z.entwurf.last(), Some(&[40.0, 60.0]));
}

#[test]
fn strasse_erst_benennen_dann_zeichnen() {
    let (_d, mut app) = mit_karte();
    klick_text(&mut app, "Straße");
    tu(&mut app, N::Name("Kirchgasse".into()));
    tu(&mut app, N::Von("1833".into()));
    klick(&mut app, [20.0, 180.0]);
    // alle Punkte zurück: Der Name bleibt
    let _ = app.update(Message::Rueckgaengig);
    assert_eq!(app.projekt().unwrap().zeichnen.felder.name, "Kirchgasse");
    klick(&mut app, [20.0, 180.0]);
    let _ = app.update(Message::MenueSchliessen);
    assert_eq!(app.projekt().unwrap().zeichnen.felder.name, "Kirchgasse");
    klick(&mut app, [20.0, 180.0]);
    klick(&mut app, [200.0, 190.0]);
    klick(&mut app, [201.0, 190.0]);
    let s = erste(&app);
    assert_eq!(s.name.as_deref(), Some("Kirchgasse"));
    assert_eq!(s.von, Some(1833));
    // gleich die nächste
    let z = &app.projekt().unwrap().zeichnen;
    assert!(z.entwurf.is_empty() && !z.fertig && z.felder.name.is_empty());
    assert_eq!(z.werkzeug, Werkzeug::Strasse);
}

#[test]
fn umschalt_und_mausrad_aendern_die_breite() {
    let (_d, mut app) = mit_karte();
    let hier = [200.0, 190.0];
    let rad = |app: &App, schritte: &[(Punkt, &str)]| {
        let n = nachrichten(app, schritte);
        n.into_iter()
            .find(|m| !matches!(m, Message::Zeichnen(N::Zeiger { .. })))
            .unwrap()
    };
    tu(&mut app, N::Werkzeug(Werkzeug::Strasse));
    let m = rad(&app, &[(hier, "umschalt"), (hier, "rad")]);
    assert!(matches!(m, Message::Zeichnen(N::Breite(f)) if f > 1.0));
    let vorher = app.projekt().unwrap().zeichnen.breite;
    let _ = app.update(m);
    assert!(app.projekt().unwrap().zeichnen.breite > vorher);
    // ohne Umschalttaste und bei anderen Werkzeugen zoomt das Mausrad
    let m = rad(&app, &[(hier, "rad")]);
    assert!(matches!(m, Message::KarteZoom { .. }));
    tu(&mut app, N::Werkzeug(Werkzeug::Grundstueck));
    let m = rad(&app, &[(hier, "umschalt"), (hier, "rad")]);
    assert!(matches!(m, Message::KarteZoom { .. }));
}
