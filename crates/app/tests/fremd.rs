//! Ein zweites Programm ändert die offene Projektdatei.

mod gemeinsam;

use gemeinsam::haselbronn;
use hausgeschichte_app::app::{App, ErfFeld, Message, ProjektTab, QuellenFeld, Workspace};
use kern::{NeueQuelle, Projekt};

fn tab(app: &App) -> &ProjektTab {
    app.projekt().unwrap()
}

/// Die Projektdatei, wie ein anderes Programm sie öffnet.
fn zweites(app: &App) -> Projekt {
    Projekt::oeffnen(&tab(app).pfad).unwrap()
}

fn quelle(titel: &str) -> NeueQuelle {
    NeueQuelle {
        titel: titel.into(),
        ..Default::default()
    }
}

fn quelle_anlegen(p: &mut Projekt, titel: &str) -> i64 {
    let q = quelle(titel);
    p.transaktion(|s| s.quelle_anlegen(&q)).unwrap().0
}

fn hat_quelle(p: &Projekt, titel: &str) -> bool {
    p.quellen_info().unwrap().iter().any(|q| q.titel == titel)
}

fn text(app: &App) -> String {
    app.meldung.clone().map(|m| m.text).unwrap_or_default()
}

#[test]
fn neuer_stand_erscheint_von_selbst() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::AlsGeprueft);
    let _ = app.update(Message::MeldungSchliessen);
    let _ = app.update(Message::FremdPruefen);
    assert!(app.meldung.is_none(), "eigene Änderung");
    assert!(tab(&app).rueckgaengig_text().is_some());

    quelle_anlegen(&mut zweites(&app), "Von außen");
    let _ = app.update(Message::FremdPruefen);
    assert!(tab(&app).quellen.iter().any(|q| q.titel == "Von außen"));
    assert!(text(&app).contains("anderes Programm"), "{}", text(&app));
    assert!(text(&app).contains("Haselbronn"), "{}", text(&app));

    // der Verlauf kennt die fremde Änderung nicht und würde sie löschen
    assert_eq!(tab(&app).rueckgaengig_text(), None);
    let _ = app.update(Message::Rueckgaengig);
    assert!(hat_quelle(&zweites(&app), "Von außen"));

    let _ = app.update(Message::MeldungSchliessen);
    let _ = app.update(Message::FremdPruefen);
    assert!(app.meldung.is_none(), "nur einmal melden");
}

#[test]
fn rueckgaengig_loescht_nichts_fremdes() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::AlsGeprueft);
    let pruefen = tab(&app).pruefen;
    quelle_anlegen(&mut zweites(&app), "Von außen");
    let _ = app.update(Message::Rueckgaengig);
    assert!(hat_quelle(&zweites(&app), "Von außen"));
    assert_eq!(tab(&app).pruefen, pruefen, "nichts zurückgenommen");
    assert!(app.meldung.clone().unwrap().fehler);
}

#[test]
fn klick_auf_altem_stand_aendert_nichts() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    let pruefen = tab(&app).pruefen;
    quelle_anlegen(&mut zweites(&app), "Von außen");
    let _ = app.update(Message::AlsGeprueft);
    assert_eq!(tab(&app).pruefen, pruefen);
    assert!(app.meldung.clone().unwrap().fehler);

    let _ = app.update(Message::AlsGeprueft);
    assert_eq!(tab(&app).pruefen, pruefen - 1, "am neuen Stand geht es");
    let _ = app.update(Message::Rueckgaengig);
    assert_eq!(tab(&app).pruefen, pruefen);
    assert!(hat_quelle(&zweites(&app), "Von außen"));
}

#[test]
fn gewaehlte_pruefstelle_bleibt_gewaehlt() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    let _ = app.update(Message::PruefenGehe(2));
    let erste = tab(&app).pruef_liste[0].id;
    let gewaehlt = tab(&app).pruef_liste[2].id;
    let person = tab(&app).pruef_aktuell.as_ref().unwrap().nennungen[0].person_id;
    let _ = app.update(Message::NameFeld {
        person,
        vorname: "Getippt".into(),
        nachname: "Name".into(),
    });
    zweites(&app).als_geprueft(erste).unwrap();
    let _ = app.update(Message::FremdPruefen);
    assert_eq!(tab(&app).pruef_aktuell.as_ref().unwrap().id, gewaehlt);
    assert_eq!(tab(&app).pruef_pos, 1);
    assert_eq!(tab(&app).namen_entwurf[&person].0, "Getippt");
}

#[test]
fn gewaehltes_personenpaar_bleibt_gewaehlt() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    let _ = app.update(Message::PruefArtWaehlen(
        hausgeschichte_app::app::PruefArt::Personen,
    ));
    let paar = |app: &App, i: usize| {
        let v = tab(app).personen_sichtbar();
        {
            let ids: Vec<i64> = v[i].personen.iter().map(|x| x.id).collect();
            ids
        }
    };
    assert!(tab(&app).personen_sichtbar().len() > 2);
    let _ = app.update(Message::PersonenGehe(2));
    let (erstes, gewaehlt) = (paar(&app, 0), paar(&app, 2));
    zweites(&app).als_verschieden(&erstes).unwrap();
    // auch die Häkchen bleiben
    let _ = app.update(Message::PersonenHaken {
        person: gewaehlt[0],
        an: false,
    });
    let haken = tab(&app).personen_angehakt();
    let _ = app.update(Message::FremdPruefen);
    assert_eq!(paar(&app, tab(&app).personen_pos), gewaehlt);
    assert_eq!(tab(&app).personen_angehakt(), haken);
}

#[test]
fn offene_maske_behaelt_getipptes() {
    let (_d, mut app) = haselbronn();
    let ids: Vec<i64> = tab(&app).fundstellen.iter().map(|f| f.id).collect();
    let _ = app.update(Message::FundstelleBearbeiten(ids[0]));
    let _ = app.update(Message::ErfFeld(ErfFeld::Bemerkung, "getippt".into()));

    // eine andere Stelle geändert: die Maske bleibt und lässt sich speichern
    zweites(&app).als_geprueft(ids[1]).unwrap();
    quelle_anlegen(&mut zweites(&app), "Von außen");
    let _ = app.update(Message::FremdPruefen);
    assert_eq!(tab(&app).erfassung.as_ref().unwrap().bemerkung, "getippt");
    let _ = app.update(Message::ErfSpeichern);
    assert!(tab(&app).erfassung.is_none(), "{}", text(&app));
    assert!(hat_quelle(&zweites(&app), "Von außen"));
}

#[test]
fn von_aussen_geaenderte_fundstelle_wird_nicht_ueberschrieben() {
    let (_d, mut app) = haselbronn();
    let id = tab(&app).fundstellen[0].id;
    let _ = app.update(Message::FundstelleBearbeiten(id));
    let _ = app.update(Message::ErfFeld(ErfFeld::Angabe, "meine".into()));

    let mut fremd = zweites(&app);
    let mut e = fremd.erfassung_von(id).unwrap().unwrap();
    e.angabe = "fremde".into();
    fremd.fundstelle_speichern(Some(id), &e).unwrap();
    let _ = app.update(Message::FremdPruefen);
    for m in [Message::ErfSpeichern, Message::FundstelleLoeschen] {
        let _ = app.update(m);
        assert!(app.meldung.clone().unwrap().fehler);
        assert_eq!(tab(&app).erfassung.as_ref().unwrap().angabe, "meine");
        let jetzt = fremd.erfassung_von(id).unwrap().unwrap();
        assert_eq!(jetzt.angabe, "fremde");
    }

    let _ = app.update(Message::ErfAbbrechen);
    let _ = app.update(Message::FundstelleBearbeiten(id));
    assert_eq!(tab(&app).erfassung.as_ref().unwrap().angabe, "fremde");
}

#[test]
fn von_aussen_geaenderte_quelle_wird_nicht_ueberschrieben() {
    let (_d, mut app) = haselbronn();
    let id = tab(&app).quellen[0].id;
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Quellen));
    let _ = app.update(Message::QuelleWaehlen(id));
    let _ = app.update(Message::QuelleBearbeiten);
    let _ = app.update(Message::QuelleFeld(QuellenFeld::Titel, "meine".into()));

    // Fremdes an anderer Stelle stört nicht
    let mut fremd = zweites(&app);
    quelle_anlegen(&mut fremd, "Von außen");
    let _ = app.update(Message::FremdPruefen);
    assert_eq!(tab(&app).quelle_entwurf.as_ref().unwrap().titel, "meine");
    assert!(!tab(&app).quelle_entwurf.as_ref().unwrap().veraltet);

    fremd.quelle_aendern(id, &quelle("fremde")).unwrap();
    let _ = app.update(Message::FremdPruefen);
    let _ = app.update(Message::QuelleSpeichern);
    assert!(app.meldung.clone().unwrap().fehler);
    assert!(hat_quelle(&fremd, "fremde"));
    assert_eq!(tab(&app).quelle_entwurf.as_ref().unwrap().titel, "meine");
}

#[test]
fn tab_im_hintergrund_wird_auch_neu_geladen() {
    let (d, mut app) = haselbronn();
    let mut fremd = zweites(&app);
    let _ = app.update(Message::NeuesProjektGewaehlt(Some(
        d.path().join("zweites.hausgeschichte"),
    )));
    let anderer = app.aktiv;
    quelle_anlegen(&mut fremd, "Von außen");
    let _ = app.update(Message::FremdPruefen);
    assert_eq!(app.aktiv, anderer);
    assert!(text(&app).contains("Haselbronn"));
}

/// Eine zweite Verbindung ohne den Kern, für Zustände, die er selbst nie herstellt.
fn roh(app: &App) -> rusqlite::Connection {
    rusqlite::Connection::open(&tab(app).pfad).unwrap()
}

#[test]
fn misslungenes_laden_wird_nachgeholt() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    let pruefen = tab(&app).pruefen;
    let c = roh(&app);
    c.execute_batch("ALTER TABLE zuordnungsregeln RENAME TO weg")
        .unwrap();
    let _ = app.update(Message::FremdPruefen);
    // Die Ansicht ist veraltet, also darf auch der nächste Klick nichts ändern
    let _ = app.update(Message::AlsGeprueft);
    let offen: i64 = c
        .query_row(
            "SELECT count(*) FROM citations WHERE status = 'pruefen'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(offen as u64, pruefen);
    c.execute_batch("ALTER TABLE weg RENAME TO zuordnungsregeln")
        .unwrap();
    let _ = app.update(Message::FremdPruefen);
    assert!(text(&app).contains("neue Stand ist geladen"));
    let _ = app.update(Message::AlsGeprueft);
    assert_eq!(tab(&app).pruefen, pruefen - 1);
}

#[test]
fn gespeichertes_gilt_auch_wenn_die_datei_gleich_danach_belegt_ist() {
    let (_d, mut app) = haselbronn();
    let id = tab(&app).fundstellen[0].id;
    let c = roh(&app);
    let ergebnis = app.projekt_mut().unwrap().aendern("Prüfen", |p| {
        p.als_geprueft(id)?;
        c.execute_batch("BEGIN EXCLUSIVE").unwrap();
        Ok::<_, kern::Fehler>(())
    });
    c.execute_batch("ROLLBACK").unwrap();
    assert_eq!(ergebnis, Ok(()));
}
