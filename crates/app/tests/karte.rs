//! Karte: Plan importieren, Abgleich, Kartenansicht mit Zoom, Hover, Klick und Handkorrektur.

mod gemeinsam;

use std::path::PathBuf;

use gemeinsam::haselbronn;
use hausgeschichte_app::app::{App, Message, Workspace};
use hausgeschichte_app::karte::{Abbildung, KartenSicht};
use iced::{Point, Size, mouse};
use iced_test::simulator;

fn klick(app: &mut App, text: &str) {
    let n: Vec<Message> = {
        let mut ui = simulator(app.view());
        ui.click(text).unwrap_or_else(|e| panic!("{text}: {e:?}"));
        ui.into_messages().collect()
    };
    for m in n {
        let _ = app.update(m);
    }
}

fn svg() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../beispiel/Hausnummernplan 1833.svg")
}

/// Haselbronn mit „Zählung 1817“ (B VII 4–5) und dem Plan von 1833 darin, Import offen.
fn mit_import() -> (tempfile::TempDir, App, i64) {
    let (d, mut app) = haselbronn();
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
    let _ = app.update(Message::MeldungSchliessen);
    let _ = app.update(Message::KarteGewaehlt(Some(svg())));
    (d, app, neu)
}

/// Wie `mit_import`, Plan importiert und die Karte offen.
fn mit_karte() -> (tempfile::TempDir, App, i64) {
    let (d, mut app, neu) = mit_import();
    let _ = app.update(Message::KarteImpZaehlung(neu));
    let _ = app.update(Message::KarteImpImportieren);
    let _ = app.update(Message::KarteImpFertig);
    let _ = app.update(Message::MeldungSchliessen);
    (d, app, neu)
}

#[test]
fn ohne_plan_ein_hinweis_mit_knopf() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Karte));
    let mut ui = simulator(app.view());
    assert!(ui.find("Noch keine Karte").is_ok());
    ui.click("Karte importieren …").unwrap();
    assert!(
        ui.into_messages()
            .any(|m| matches!(m, Message::KarteImportieren))
    );
}

#[test]
fn import_mit_abgleich_und_rueckgaengig() {
    let (_d, mut app, neu) = mit_import();
    {
        let imp = app.projekt().unwrap().karten_import.as_ref().unwrap();
        assert_eq!(imp.name, "Hausnummernplan 1833");
        assert!(imp.ergebnis.is_none());
    }
    let _ = app.update(Message::KarteImpName("Hausnummernplan 1833".into()));
    let _ = app.update(Message::KarteImpZaehlung(neu));
    let _ = app.update(Message::KarteImpJahr("18x3".into()));
    klick(&mut app, "Importieren");
    assert!(app.meldung.as_ref().unwrap().fehler, "Jahr ist keine Zahl");
    let _ = app.update(Message::KarteImpJahr("1833".into()));
    klick(&mut app, "Importieren");
    {
        let p = app.projekt().unwrap();
        let e = p.karten_import.as_ref().unwrap().ergebnis.as_ref().unwrap();
        assert_eq!(e.nummern, 164);
        assert!(e.zugeordnet > 150, "{}", e.zugeordnet);
        assert_eq!(p.rueckgaengig_text(), Some("Karte importieren"));
        assert_eq!(p.plaene.len(), 1);
        assert_eq!(p.plaene[0].jahr, Some(1833));
    }
    {
        let mut ui = simulator(app.view());
        assert!(ui.find("Passt").is_ok());
        assert!(ui.find("Nur im Plan").is_ok());
        assert!(ui.find("Nur im Projekt").is_ok());
    }
    klick(&mut app, "Zur Karte");
    let p = app.projekt().unwrap();
    assert!(p.karten_import.is_none());
    assert_eq!(p.workspace, Workspace::Karte);
    assert_eq!(
        p.plan.as_ref().map(|a| a.plan.name.as_str()),
        Some("Hausnummernplan 1833")
    );
    let _ = app.update(Message::Rueckgaengig);
    let p = app.projekt().unwrap();
    assert!(p.plaene.is_empty());
    assert!(p.plan.is_none());
}

#[test]
fn import_abbrechen_aendert_nichts() {
    let (_d, mut app, _) = mit_import();
    klick(&mut app, "Abbrechen");
    let p = app.projekt().unwrap();
    assert!(p.karten_import.is_none());
    assert!(p.plaene.is_empty());
}

#[test]
fn zoomen_verschieben_ganz_zeigen() {
    let (_d, mut app, _) = mit_karte();
    klick(&mut app, "Vergrößern");
    let s = app.projekt().unwrap().karten_sicht;
    assert!((s.zoom - 1.5).abs() < 1e-6, "{s:?}");
    let _ = app.update(Message::KarteVerschieben([100.0, -50.0]));
    let s = app.projekt().unwrap().karten_sicht;
    let [x, y] = s.mitte.unwrap();
    assert!((x - (1600.0 / 2.0 + 100.0)).abs() < 1e-6 && (y - (1100.0 / 2.0 - 50.0)).abs() < 1e-6);
    // Mausrad um einen Punkt: der Punkt bleibt, wo er war
    let _ = app.update(Message::KarteZoom {
        faktor: 2.0,
        um: Some([0.0, 0.0]),
    });
    let s = app.projekt().unwrap().karten_sicht;
    assert!((s.zoom - 3.0).abs() < 1e-6);
    let [x2, _] = s.mitte.unwrap();
    assert!((x2 - x / 2.0).abs() < 1e-6);
    klick(&mut app, "Verkleinern");
    assert!((app.projekt().unwrap().karten_sicht.zoom - 2.0).abs() < 1e-6);
    klick(&mut app, "Ganz zeigen");
    assert_eq!(app.projekt().unwrap().karten_sicht, KartenSicht::default());
}

#[test]
fn abbildung_hin_und_zurueck() {
    let rahmen = [0.0, 0.0, 200.0, 100.0];
    let a = Abbildung::neu(rahmen, KartenSicht::default(), Size::new(400.0, 400.0));
    // ganz gezeigt: Breite füllt (mit Rand), Mitte in der Mitte
    let m = a.zu_schirm([100.0, 50.0]);
    assert!((m.x - 200.0).abs() < 1e-3 && (m.y - 200.0).abs() < 1e-3);
    let p = a.zu_plan(Point::new(10.0, 300.0));
    let zurueck = a.zu_schirm(p);
    assert!((zurueck.x - 10.0).abs() < 1e-3 && (zurueck.y - 300.0).abs() < 1e-3);
    let gezoomt = Abbildung::neu(
        rahmen,
        KartenSicht {
            zoom: 2.0,
            mitte: Some([50.0, 50.0]),
        },
        Size::new(400.0, 400.0),
    );
    assert!((gezoomt.massstab - 2.0 * a.massstab).abs() < 1e-6);
    let m = gezoomt.zu_schirm([50.0, 50.0]);
    assert!((m.x - 200.0).abs() < 1e-3);
}

#[test]
fn klick_zeigt_das_haus_neben_der_karte() {
    let (_d, mut app, neu) = mit_karte();
    let id = {
        let plan = app.projekt().unwrap().plan.as_ref().unwrap();
        plan.flaechen
            .iter()
            .find(|f| f.nr.as_deref() == Some("102"))
            .unwrap()
            .id
    };
    let _ = app.update(Message::KarteKlick(id));
    let p = app.projekt().unwrap();
    assert_eq!(p.workspace, Workspace::Karte);
    let h = p.haus_neben_der_karte().unwrap();
    assert_eq!((h.zaehlung_id, h.nr.as_str()), (neu, "102"));
    // ein Name zeigt an derselben Stelle seine Herkunft, Schließen führt zum Haus zurück
    let ereignis = h.quellen[0].fundstellen[0].nennungen[0].ereignis_id;
    let _ = app.update(Message::NennungWaehlen(ereignis));
    assert!(simulator(app.view()).find("Herkunft").is_ok());
    let _ = app.update(Message::HerkunftSchliessen);
    // weiter zum nächsten Haus und zurück
    klick(&mut app, "103");
    let p = app.projekt().unwrap();
    assert_eq!(p.haus_neben_der_karte().unwrap().nr, "103");
    let _ = app.update(Message::KarteHaus("102".into()));
    // beim Bearbeiten steht rechts das Werkzeug
    let um = || Message::Zeichnen(hausgeschichte_app::zeichnen::Nachricht::Umschalten);
    let _ = app.update(um());
    assert!(app.projekt().unwrap().haus_neben_der_karte().is_none());
    let _ = app.update(um());
    let _ = app.update(Message::KarteHausZu);
    assert!(simulator(app.view()).find("Legende").is_ok());
    let _ = app.update(Message::KarteKlick(id));
    klick(&mut app, "Groß öffnen");
    let p = app.projekt().unwrap();
    assert_eq!(p.workspace, Workspace::Haeuser);
    assert_eq!(p.haus.as_ref().unwrap().nr, "102");
    klick(&mut app, "Auf der Karte zeigen");
    let p = app.projekt().unwrap();
    assert_eq!(p.workspace, Workspace::Karte);
    assert_eq!(p.karte_schwebe, Some(id));
    assert!(p.karten_sicht.zoom > 1.0);
    let f = p.plan.as_ref().unwrap().flaeche(id).unwrap();
    assert_eq!(p.karten_sicht.mitte, Some(f.mitte()));
    assert_eq!(p.haus_neben_der_karte().unwrap().nr, "102");
}

#[test]
fn hover_ueber_der_kartenmitte() {
    let (_d, mut app, _) = mit_karte();
    let id = {
        let plan = app.projekt().unwrap().plan.as_ref().unwrap();
        plan.flaechen
            .iter()
            .find(|f| f.nr.as_deref() == Some("102"))
            .unwrap()
            .id
    };
    let _ = app.update(Message::KarteZeigen(id));
    let _ = app.update(Message::KarteSchweben(None));
    let mut ui = simulator(app.view());
    let ziel = ui.find(hausgeschichte_app::karte::kartenflaeche()).unwrap();
    let mitte = iced_test::selector::Bounded::visible_bounds(&ziel)
        .unwrap()
        .center();
    // der Simulator gibt dem Canvas seinen eigenen Mauszeiger mit, nicht den des Ereignisses
    ui.point_at(mitte);
    let _ = ui.simulate([iced::Event::Mouse(mouse::Event::CursorMoved {
        position: mitte,
    })]);
    let nachrichten: Vec<Message> = ui.into_messages().collect();
    assert!(
        nachrichten
            .iter()
            .any(|m| matches!(m, Message::KarteSchweben(Some(x)) if *x == id)),
        "{nachrichten:?}"
    );
}

#[test]
fn flaeche_von_hand_zuordnen() {
    let (_d, mut app, neu) = mit_karte();
    let frei = {
        let p = app.projekt().unwrap();
        let plan = p.plan.as_ref().unwrap();
        plan.flaechen
            .iter()
            .find(|f| f.haus_id.is_none() && f.art == kern::FlaechenArt::Haus)
            .unwrap()
            .id
    };
    let _ = app.update(Message::KarteKlick(frei));
    assert_eq!(app.projekt().unwrap().karte_auswahl, Some(frei));
    assert_eq!(app.projekt().unwrap().workspace, Workspace::Karte);
    let _ = app.update(Message::KarteNummer("999".into()));
    klick(&mut app, "Zuordnen");
    assert!(app.meldung.as_ref().unwrap().fehler);
    assert!(app.meldung.as_ref().unwrap().text.contains("999"));
    let _ = app.update(Message::KarteNummer("161".into()));
    klick(&mut app, "Zuordnen");
    let p = app.projekt().unwrap();
    assert_eq!(p.rueckgaengig_text(), Some("Fläche zuordnen"));
    assert_eq!(p.karte_auswahl, None);
    let f = p.plan.as_ref().unwrap().flaeche(frei).unwrap();
    assert_eq!(f.nr.as_deref(), Some("161"));
    assert_eq!(p.projekt.haus_id(neu, "161").unwrap(), f.haus_id);
    let _ = app.update(Message::Rueckgaengig);
    let p = app.projekt().unwrap();
    assert_eq!(p.plan.as_ref().unwrap().flaeche(frei).unwrap().nr, None);
}

#[test]
fn datei_menue_karte_importieren() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::DateiAnsicht);
    let mut ui = simulator(app.view());
    ui.click("Karte importieren …").unwrap();
    assert!(
        ui.into_messages()
            .any(|m| matches!(m, Message::KarteImportieren))
    );
}

// ---------- Häuser per Klick setzen ----------

/// Zwei Häuser im Plan, dazwischen freies Papier.
const KLEINER_PLAN: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 300 100">
  <rect x="10" y="30" width="40" height="40" fill="#f55"/>
  <text x="25" y="55" font-size="10">1</text>
  <rect x="250" y="30" width="40" height="40" fill="#f55"/>
  <text x="265" y="55" font-size="10">2</text>
</svg>"##;

/// Kleines Projekt mit den Häusern 1, 2, 3, 3 ½ und 4, geöffnet, ohne Karte.
fn kleines_projekt() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let pfad = dir.path().join("klein.hausgeschichte");
    let mut p = kern::Projekt::neu(&pfad).unwrap();
    p.transaktion(|s| {
        for nr in ["1", "2", "3", "3 ½", "4"] {
            s.haus_in(1, nr)?;
        }
        Ok(())
    })
    .unwrap();
    drop(p);
    let mut app = App::mit_zuletzt(Some(dir.path().join("zuletzt.json")));
    let _ = app.update(Message::OeffnenGewaehlt(Some(pfad)));
    (dir, app)
}

fn mit_kleinem_plan() -> (tempfile::TempDir, App) {
    let (d, mut app) = kleines_projekt();
    let svg = d.path().join("plan.svg");
    std::fs::write(&svg, KLEINER_PLAN).unwrap();
    let _ = app.update(Message::KarteGewaehlt(Some(svg)));
    let _ = app.update(Message::KarteImpImportieren);
    let _ = app.update(Message::KarteImpFertig);
    let _ = app.update(Message::MeldungSchliessen);
    (d, app)
}

fn fehlend(app: &App) -> Vec<String> {
    let p = app.projekt().unwrap();
    p.plan_abgleich.as_ref().unwrap().nur_im_projekt.clone()
}

/// Klick mitten in den Kartenbereich, wie mit der Maus.
fn klick_in_die_karte(app: &mut App) -> Vec<Message> {
    let nachrichten: Vec<Message> = {
        let mut ui = simulator(app.view());
        let ziel = ui.find(hausgeschichte_app::karte::kartenflaeche()).unwrap();
        let mitte = iced_test::selector::Bounded::visible_bounds(&ziel)
            .unwrap()
            .center();
        ui.point_at(mitte);
        let _ = ui.simulate([
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ]);
        ui.into_messages().collect()
    };
    for m in &nachrichten {
        let _ = app.update(m.clone());
    }
    nachrichten
}

#[test]
fn nummer_waehlen_und_in_die_karte_klicken() {
    let (_d, mut app) = mit_kleinem_plan();
    assert_eq!(fehlend(&app), ["3", "3 ½", "4"]);
    klick(&mut app, "3 ½");
    assert_eq!(app.projekt().unwrap().karte_setzen.as_deref(), Some("3 ½"));
    let n = klick_in_die_karte(&mut app);
    assert!(
        n.iter().any(|m| matches!(m, Message::KarteSetzenBei([x, y])
                if (x - 150.0).abs() < 1.0 && (y - 50.0).abs() < 1.0)),
        "{n:?}"
    );
    assert_eq!(fehlend(&app), ["3", "4"]);
    let p = app.projekt().unwrap();
    assert_eq!(p.workspace, Workspace::Karte, "die Karte bleibt offen");
    assert_eq!(p.karte_setzen.as_deref(), Some("4"), "die nächste ist dran");
    assert_eq!(p.rueckgaengig_text(), Some("Haus auf die Karte setzen"));

    // verklickt: zurück, und dieselbe Nummer ist wieder dran
    let _ = app.update(Message::Rueckgaengig);
    assert_eq!(fehlend(&app), ["3", "3 ½", "4"]);
    assert_eq!(app.projekt().unwrap().karte_setzen.as_deref(), Some("3 ½"));
    klick(&mut app, "Fertig");
    assert_eq!(app.projekt().unwrap().karte_setzen, None);
}

#[test]
fn nach_der_letzten_nummer_ist_schluss() {
    let (_d, mut app) = mit_kleinem_plan();
    let _ = app.update(Message::KarteSetzen("4".into()));
    for x in [100.0, 150.0, 200.0] {
        let _ = app.update(Message::KarteSetzenBei([x, 50.0]));
    }
    // nach der 4 geht es vorn bei der 3 weiter
    assert!(fehlend(&app).is_empty());
    assert_eq!(app.projekt().unwrap().karte_setzen, None);
    // ohne gewählte Nummer setzt ein Klick nichts
    let vorher = app.projekt().unwrap().plan.clone();
    let _ = app.update(Message::KarteSetzenBei([120.0, 50.0]));
    assert_eq!(app.projekt().unwrap().plan, vorher);
}

#[test]
fn klick_neben_den_plan_meldet_und_die_nummer_bleibt_dran() {
    let (_d, mut app) = mit_kleinem_plan();
    let _ = app.update(Message::KarteSetzen("3".into()));
    let _ = app.update(Message::KarteSetzenBei([-5.0, 50.0]));
    assert!(app.meldung.as_ref().unwrap().fehler);
    assert_eq!(app.projekt().unwrap().karte_setzen.as_deref(), Some("3"));
    assert_eq!(fehlend(&app).len(), 3);
}

#[test]
fn gesetztes_haus_anwaehlen_und_wegnehmen() {
    let (_d, mut app) = mit_kleinem_plan();
    let _ = app.update(Message::KarteSetzen("3 ½".into()));
    let _ = app.update(Message::KarteSetzenBei([30.0, 50.0]));
    let _ = app.update(Message::KarteSetzenEnde);
    let id = {
        let plan = app.projekt().unwrap().plan.as_ref().unwrap();
        let f = plan
            .flaechen
            .iter()
            .find(|f| f.nr.as_deref() == Some("3 ½"));
        let f = f.unwrap();
        let (_, _, unten) = hausgeschichte_app::karte::tooltip_zeilen(f);
        assert!(unten.contains("von Hand gesetzt"), "{unten}");
        f.id
    };
    klick(&mut app, "3 ½");
    assert_eq!(app.projekt().unwrap().karte_auswahl, Some(id));
    klick(&mut app, "Von der Karte nehmen");
    assert_eq!(fehlend(&app), ["3", "3 ½", "4"]);
    let p = app.projekt().unwrap();
    assert_eq!(p.karte_auswahl, None);
    assert_eq!(p.rueckgaengig_text(), Some("Haus von der Karte nehmen"));
}

#[test]
fn anderer_plan_beendet_das_setzen() {
    let (d, mut app) = mit_kleinem_plan();
    let erster = app.projekt().unwrap().plan_id.unwrap();
    let _ = app.update(Message::KarteGewaehlt(Some(d.path().join("plan.svg"))));
    let _ = app.update(Message::KarteImpImportieren);
    let _ = app.update(Message::KarteImpFertig);
    let _ = app.update(Message::KarteSetzen("3".into()));
    let _ = app.update(Message::PlanWaehlen(erster));
    assert_eq!(app.projekt().unwrap().karte_setzen, None);
}

// ---------- Bild als Grundlage ----------

fn scan(ordner: &std::path::Path) -> PathBuf {
    let pfad = ordner.join("uraufnahme.png");
    image::RgbImage::from_fn(600, 400, |x, y| {
        if (x / 50 + y / 50) % 2 == 0 {
            image::Rgb([244, 236, 214])
        } else {
            image::Rgb([226, 212, 180])
        }
    })
    .save(&pfad)
    .unwrap();
    pfad
}

#[test]
fn scan_importieren_und_haeuser_darauf_setzen() {
    let (d, mut app) = kleines_projekt();
    let _ = app.update(Message::KarteGewaehlt(Some(scan(d.path()))));
    klick(&mut app, "Importieren");
    {
        let p = app.projekt().unwrap();
        assert!(p.karten_import.is_none(), "kein Abgleich nötig");
        assert_eq!(p.workspace, Workspace::Karte);
        assert!(p.plan.as_ref().unwrap().bild);
        assert_eq!(p.plan_bild.as_ref().map(|b| b.0), p.plan_id);
    }
    assert_eq!(fehlend(&app).len(), 5);
    let _ = app.update(Message::MeldungSchliessen);
    klick(&mut app, "1");
    let _ = klick_in_die_karte(&mut app);
    assert_eq!(fehlend(&app), ["2", "3", "3 ½", "4"]);
    let _ = app.update(Message::Rueckgaengig);
    let _ = app.update(Message::Rueckgaengig);
    let p = app.projekt().unwrap();
    assert!(p.plan.is_none() && p.plan_bild.is_none());
}

#[test]
fn kaputtes_bild_meldet_einen_fehler() {
    let (d, mut app) = kleines_projekt();
    let pfad = d.path().join("kaputt.jpg");
    std::fs::write(&pfad, "kein Bild").unwrap();
    let _ = app.update(Message::KarteGewaehlt(Some(pfad)));
    let _ = app.update(Message::KarteImpImportieren);
    let m = app.meldung.as_ref().unwrap();
    assert!(m.fehler && m.text.contains("PNG"), "{}", m.text);
    assert!(app.projekt().unwrap().plaene.is_empty());
}

#[test]
fn verlauf_haelt_die_speichergrenze() {
    use hausgeschichte_app::app::{VERLAUF_MAX, VERLAUF_MAX_BYTES, zu_viele_staende};
    let mb = 1024 * 1024;
    assert_eq!(zu_viele_staende(&[mb; VERLAUF_MAX]), 0);
    assert_eq!(zu_viele_staende(&[mb; VERLAUF_MAX + 2]), 2);
    assert_eq!(
        zu_viele_staende(&[30 * mb; 10]),
        2,
        "8 × 30 MB passen in 256 MB"
    );
    assert_eq!(
        zu_viele_staende(&[VERLAUF_MAX_BYTES + 1]),
        0,
        "der letzte bleibt"
    );
    assert_eq!(zu_viele_staende(&[]), 0);
}

#[test]
fn liste_ist_auch_im_kleinen_fenster_da() {
    let (_d, mut app) = mit_kleinem_plan();
    let _ = app.update(Message::KarteSetzen("4".into()));
    let mut ui = iced_test::simulator::Simulator::with_size(
        iced::Settings::default(),
        (1024.0, 700.0),
        app.view(),
    );
    // in dieser Höhe reicht der Platz nicht für alles; Scrollen muss zur Liste führen
    ui.point_at(iced::Point::new(900.0, 550.0));
    let _ = ui.simulate([iced::Event::Mouse(mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Pixels { x: 0.0, y: -2000.0 },
    })]);
    let titel = ui.find("Noch nicht auf der Karte (3)").unwrap();
    let sichtbar = titel.visible_bounds().map_or(0.0, |b| b.height);
    assert!(sichtbar > 10.0, "{titel:?}");
}
