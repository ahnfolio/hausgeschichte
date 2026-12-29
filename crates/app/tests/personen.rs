//! Prüfen › Personen: ähnliche Personen in verschiedenen Häusern vergleichen, die Listen
//! mit Entschiedenem, und die
//! Herkunft-Leiste mit „Auch genannt in“.

mod gemeinsam;

use gemeinsam::haselbronn;
use hausgeschichte_app::app::{App, Message, PaarFilter, PruefArt, Workspace};
use hausgeschichte_app::personen::Abschnitt;
use iced_test::simulator;
use kern::Einschaetzung;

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

fn sichtbar(app: &App, text: &str) -> bool {
    let mut ui = simulator(app.view());
    ui.find(text).is_ok()
}

/// Zahl der Vergleiche in der Arbeitsliste (mit Filter).
fn paare(app: &App) -> usize {
    app.projekt().unwrap().personen_sichtbar().len()
}

/// Die zwei Angehakten: (frühere, spätere) Person.
fn paar(app: &App) -> (i64, i64) {
    let v = app.projekt().unwrap().personen_angehakt();
    assert_eq!(v.len(), 2, "vorab ist ein Paar angehakt");
    (v[0], v[1])
}

fn personen() -> (tempfile::TempDir, App, usize) {
    let (d, mut app) = haselbronn();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    klick(&mut app, "Personen");
    let p = app.projekt().unwrap();
    assert_eq!(p.pruef_art, PruefArt::Personen);
    let n = paare(&app);
    assert!(n > 10, "Haselbronn hat Vergleiche über Häuser hinweg: {n}");
    (d, app, n)
}

#[test]
fn umschalten_auf_personen() {
    let (_d, app, _) = personen();
    for text in [
        "Angehakte sind dieselbe Person",
        "Vater → Sohn",
        "umdrehen",
        "Angehakte sind verschiedene Personen",
        "Zu vergleichen",
        "Erledigt",
        "Gleicher Name, verschiedene Personen",
        "Haus",
        "Beruf",
        "Ehe mit",
        "Genannt",
        "Familie",
        "passt",
        "Überspringen",
        "Alle",
        "Umzug?",
        "Häufige Namen ausblenden",
        "Fundstellen",
        "Ähnliche Namen",
    ] {
        assert!(sichtbar(&app, text), "„{text}“ fehlt");
    }
    // sortiert nach Stärke, dann nach Seltenheit
    let p = app.projekt().unwrap();
    let v = p.personen_sichtbar();
    for w in v.windows(2) {
        let k = |x: &kern::PersonenKandidat| (x.staerke(), x.haeufigkeit);
        assert!(k(w[0]) <= k(w[1]), "{:?} vor {:?}", k(w[0]), k(w[1]));
    }
    // jede Person der ersten Gruppe hat eine Spalte, das stärkste Paar ist angehakt
    let spalten: Vec<i64> = v[0].personen.iter().map(|x| x.id).collect();
    assert_eq!(p.personen_spalten(), spalten);
    assert_eq!(p.personen_ansichten.len(), spalten.len());
    let h = &v[0].hinweise[0];
    assert_eq!(paar(&app), (h.a, h.b));
}

#[test]
fn dieselbe_person_und_rueckgaengig() {
    let (_d, mut app, n) = personen();
    let (a, b) = paar(&app);
    klick(&mut app, "Angehakte sind dieselbe Person");
    let p = app.projekt().unwrap();
    assert!(paare(&app) < n, "{} von {n}", paare(&app));
    assert_eq!(p.rueckgaengig_text(), Some("Personen zusammenführen"));
    let ueber = [a, b].map(|id| p.projekt.person_ansicht(id).unwrap().is_some());
    assert_eq!(ueber.iter().filter(|x| **x).count(), 1, "eine bleibt");
    let m = app.meldung.as_ref().unwrap();
    assert!(!m.fehler && m.text.contains("zusammengeführt"), "{m:?}");
    // die Liste ist beim nächsten Vergleich
    assert_ne!(paar(&app), (a, b));

    let _ = app.update(Message::Rueckgaengig);
    assert_eq!(paare(&app), n);
    assert_eq!(paar(&app), (a, b));
}

#[test]
fn vater_sohn_nach_zeitraum_und_umgedreht() {
    let (_d, mut app, n) = personen();
    let (a, b) = paar(&app);
    klick(&mut app, "Vater → Sohn");
    let p = app.projekt().unwrap();
    assert_eq!(p.rueckgaengig_text(), Some("Vater und Sohn verknüpfen"));
    let sohn = p.projekt.person_ansicht(b).unwrap().unwrap();
    assert_eq!(sohn.vater.map(|v| v.id), Some(a), "der Frühere ist Vater");
    assert_eq!(paare(&app), n - 1);

    // umgedreht: der Spätere ist Vater
    let (c, d) = paar(&app);
    klick(&mut app, "umdrehen");
    assert!(app.projekt().unwrap().personen_umgedreht);
    klick(&mut app, "Vater → Sohn");
    let p = app.projekt().unwrap();
    let sohn = p.projekt.person_ansicht(c).unwrap().unwrap();
    assert_eq!(sohn.vater.map(|v| v.id), Some(d));
    assert!(
        !p.personen_umgedreht,
        "beim nächsten Paar wieder nach Zeitraum"
    );
}

#[test]
fn verschiedene_personen() {
    let (_d, mut app, n) = personen();
    let (a, b) = paar(&app);
    klick(&mut app, "Angehakte sind verschiedene Personen");
    let p = app.projekt().unwrap();
    assert_eq!(paare(&app), n - 1);
    assert_eq!(p.rueckgaengig_text(), Some("Als verschieden markieren"));
    assert!(
        p.personen_gruppen
            .iter()
            .flat_map(|g| &g.hinweise)
            .all(|x| (x.a, x.b) != (a, b) && (x.a, x.b) != (b, a))
    );
    assert!(app.meldung.as_ref().unwrap().text.contains("verschieden"));
}

#[test]
fn ueberspringen_rueckt_weiter() {
    let (_d, mut app, n) = personen();
    let erstes = paar(&app);
    klick(&mut app, "Überspringen");
    assert_eq!(app.projekt().unwrap().personen_pos, 1);
    assert_ne!(paar(&app), erstes);
    assert_eq!(paare(&app), n, "nichts entschieden");
}

#[test]
fn filter_wirkt() {
    let (_d, mut app, n) = personen();
    klick(&mut app, "Umzug?");
    let p = app.projekt().unwrap();
    assert_eq!(p.personen_filter, PaarFilter::Umzug);
    let umzug = paare(&app);
    assert!(umzug > 0 && umzug < n, "{umzug} von {n}");
    assert!(p.personen_sichtbar().iter().all(|x| {
        x.hinweise
            .iter()
            .flat_map(|h| &h.einschaetzungen)
            .any(|e| matches!(e, Einschaetzung::Umzug))
    }));
    // die Zahl am Filter stimmt
    assert!(sichtbar(&app, &umzug.to_string()));
    assert_eq!(p.personen_anzahl(PaarFilter::Umzug), umzug);

    klick(&mut app, "Alle");
    assert_eq!(paare(&app), n);
    klick(&mut app, "Häufige Namen ausblenden");
    let p = app.projekt().unwrap();
    assert!(p.personen_ohne_haeufige);
    assert!(
        p.personen_sichtbar()
            .iter()
            .all(|x| x.haeufigkeit < kern::ueber_haeuser::HAEUFIG)
    );
}

/// Führt das erste Paar zusammen und öffnet das Haus der behaltenen Person mit ihrer Herkunft.
fn herkunft_nach_zusammenfuehren() -> (tempfile::TempDir, App, i64, String) {
    let (d, mut app, _) = personen();
    let (a, b) = paar(&app);
    let _ = app.update(Message::PersonenDieselbe);
    let p = app.projekt().unwrap();
    let person = if p.projekt.person_ansicht(a).unwrap().is_some() {
        a
    } else {
        b
    };
    let ansicht = p.projekt.person_ansicht(person).unwrap().unwrap();
    assert!(ansicht.haeuser.len() >= 2, "{ansicht:?}");
    let erstes = ansicht.haeuser[0].haus.clone().unwrap();
    let anderes = ansicht.haeuser[1].haus.clone().unwrap();
    let _ = app.update(Message::HausInZaehlung(
        erstes.zaehlung_id,
        erstes.nr.clone(),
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
        .find(|n| n.person_id == person)
        .unwrap()
        .ereignis_id;
    let _ = app.update(Message::NennungWaehlen(ereignis));
    (d, app, person, anderes.nr)
}

#[test]
fn herkunft_zeigt_auch_genannt_in() {
    let (_d, mut app, _, anderes) = herkunft_nach_zusammenfuehren();
    assert!(sichtbar(&app, "Herkunft"));
    assert!(sichtbar(&app, "Auch genannt in"));
    let knopf = format!("Nr. {anderes}");
    assert!(sichtbar(&app, &knopf), "{knopf}");
    klick(&mut app, &knopf);
    let p = app.projekt().unwrap();
    assert_eq!(p.workspace, Workspace::Haeuser);
    assert_eq!(p.haus.as_ref().unwrap().nr, anderes);
}

#[test]
fn herkunft_zeigt_vater_und_kinder() {
    let (_d, mut app, person, _) = herkunft_nach_zusammenfuehren();
    // irgendeine andere Person als Sohn verknüpfen
    let sohn = app.projekt().unwrap().personen_gruppen[0].personen[1].id;
    let sohn = if sohn == person {
        app.projekt().unwrap().personen_gruppen[0].personen[0].id
    } else {
        sohn
    };
    let p = app.projekt_mut().unwrap();
    p.aendern("Vater und Sohn verknüpfen", |pr| {
        pr.als_vater_sohn(person, sohn)
    })
    .unwrap();
    p.neu_laden().unwrap();
    assert!(sichtbar(&app, "Kind"), "Abschnitt Kind");
}

#[test]
fn herkunft_oeffnet_aehnliche_personen() {
    let (_d, mut app) = haselbronn();
    // eine Person mit mindestens einem Paar
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    let _ = app.update(Message::PruefArtWaehlen(PruefArt::Personen));
    let (a, _) = paar(&app);
    let haus = app
        .projekt()
        .unwrap()
        .projekt
        .person_ansicht(a)
        .unwrap()
        .unwrap()
        .haeuser[0]
        .haus
        .clone()
        .unwrap();
    let _ = app.update(Message::PruefArtWaehlen(PruefArt::Fundstellen));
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
        .find(|n| n.person_id == a)
        .unwrap()
        .ereignis_id;
    let _ = app.update(Message::NennungWaehlen(ereignis));
    let n = app.projekt().unwrap().herkunft_aehnliche;
    assert!(n > 0);
    let knopf = format!("Ähnliche Personen in anderen Häusern ({n})");
    klick(&mut app, &knopf);
    let p = app.projekt().unwrap();
    assert_eq!(p.workspace, Workspace::Pruefen);
    assert_eq!(p.pruef_art, PruefArt::Personen);
    assert_eq!(p.personen_fokus, Some(a));
    assert_eq!(paare(&app), 1, "alle ähnlichen stehen nebeneinander");
    assert!(p.personen_spalten().len() > n);
    assert!(p.personen_angehakt().contains(&a));
    // der Fokus lässt sich aufheben
    klick(&mut app, "Alle Personen zeigen");
    assert_eq!(app.projekt().unwrap().personen_fokus, None);
}

/// „Hans Dreimal“ in drei Häusern derselben Zählung, einmal „Johann“ geschrieben.
fn drei() -> (tempfile::TempDir, App, Vec<i64>) {
    let (d, mut app) = haselbronn();
    let p = app.projekt_mut().unwrap();
    let q = p.quellen[0].id;
    let mut ids = Vec::new();
    for (nr, vor, beruf) in [
        ("901", "Hans", "Bäcker"),
        ("902", "Hans", "Bäcker"),
        ("903", "Johann", "Müller"),
    ] {
        let f = p
            .projekt
            .fundstelle_speichern(
                None,
                &kern::Erfassung {
                    quelle: q,
                    angabe: format!("Nr. {nr}"),
                    haus: nr.into(),
                    nennungen: vec![kern::ErfassteNennung {
                        vorname: vor.into(),
                        nachname: "Dreimal".into(),
                        beruf: beruf.into(),
                        rolle: "Besitzer".into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            )
            .unwrap();
        ids.push(p.projekt.fundstelle(f).unwrap().unwrap().nennungen[0].person_id);
    }
    p.neu_laden().unwrap();
    let _ = app.update(Message::PersonenFokus(Some(ids[0])));
    let p = app.projekt().unwrap();
    assert_eq!(p.personen_spalten().len(), 3, "drei Spalten");
    // die vorab Angehakten stehen vorn
    assert_eq!(p.personen_spalten()[..2], p.personen_angehakt());
    (d, app, ids)
}

fn melden_ok(app: &App) -> String {
    let m = app.meldung.as_ref().unwrap();
    assert!(!m.fehler, "{m:?}");
    m.text.clone()
}

#[test]
fn drei_personen_auf_einmal_zusammenfuehren() {
    let (_d, mut app, ids) = drei();
    for text in [
        "Wer ist dieselbe Person?",
        "3 Personen",
        "passt nicht: anderes Haus",
        "passt",
    ] {
        assert!(sichtbar(&app, text), "„{text}“ fehlt");
    }
    klick(&mut app, "Alle anhaken");
    assert!(sichtbar(&app, "passt nicht: anderer Beruf"));
    // bei dreien gibt es kein Vater und Sohn
    assert!(!sichtbar(&app, "Vater → Sohn"));
    // der andere Name lässt sich wählen
    assert!(sichtbar(&app, "Gemeinsamer Name"));
    let _ = app.update(Message::PersonenName(ids[2]));
    klick(&mut app, "Angehakte sind dieselbe Person");
    assert!(melden_ok(&app).contains("3 Personen zu Johann Dreimal"));
    let p = app.projekt().unwrap();
    let a = p.projekt.person_ansicht(ids[2]).unwrap().unwrap();
    assert_eq!((a.name.as_str(), a.haeuser.len()), ("Johann Dreimal", 3));
    assert_eq!(p.personen_fokus, Some(ids[2]));

    // steht jetzt unter „Erledigt“, mit allen Nennungen
    klick(&mut app, "Erledigt");
    let p = app.projekt().unwrap();
    assert_eq!(p.personen_abschnitt, Abschnitt::Erledigt);
    assert_eq!(p.personen_spalten(), [ids[2]]);
    for text in [
        "Zusammengeführt",
        "3 Nennungen",
        "geschrieben: Hans Dreimal · Bäcker",
    ] {
        assert!(sichtbar(&app, text), "„{text}“ fehlt");
    }

    // ein Schritt zurück trennt alle drei wieder
    let _ = app.update(Message::Rueckgaengig);
    let p = app.projekt().unwrap();
    assert!(p.personen_erledigt.is_empty());
    for id in ids {
        assert!(p.projekt.person_ansicht(id).unwrap().is_some());
    }
}

#[test]
fn nicht_angehakte_bleiben_offen() {
    let (_d, mut app, ids) = drei();
    klick(&mut app, "Keine anhaken");
    klick(&mut app, "Angehakte sind dieselbe Person");
    assert_eq!(
        app.projekt().unwrap().personen_spalten(),
        ids,
        "nichts passiert"
    );
    for person in [ids[0], ids[1]] {
        let _ = app.update(Message::PersonenHaken { person, an: true });
    }
    klick(&mut app, "Angehakte sind dieselbe Person");
    melden_ok(&app);
    // derselbe Fall bleibt stehen, mit den zwei übrigen vorab angehakt
    let p = app.projekt().unwrap();
    assert_eq!(p.personen_spalten().len(), 2);
    assert_eq!(p.personen_angehakt().len(), 2);
    assert!(p.personen_spalten().contains(&ids[2]));
    assert!(p.personen_verschiedene.is_empty());
}

#[test]
fn verschiedene_stehen_in_der_liste_und_lassen_sich_aendern() {
    let (_d, mut app, ids) = drei();
    // zwei als verschieden: der Vergleich bleibt über den dritten offen
    let _ = app.update(Message::PersonenAlleHaken(false));
    for person in [ids[0], ids[1]] {
        let _ = app.update(Message::PersonenHaken { person, an: true });
    }
    klick(&mut app, "Angehakte sind verschiedene Personen");
    melden_ok(&app);
    assert_eq!(app.projekt().unwrap().personen_spalten().len(), 3);
    // zusammen angehakt geht „dieselbe Person“ nicht mehr, der Grund steht da
    klick(&mut app, "Alle anhaken");
    let _ = app.update(Message::PersonenDieselbe);
    let m = app.meldung.as_ref().unwrap();
    assert!(
        m.fehler && m.text.contains("als verschieden markiert"),
        "{m:?}"
    );

    klick(&mut app, "Gleicher Name, verschiedene Personen");
    let p = app.projekt().unwrap();
    assert_eq!(p.personen_verschiedene.len(), 1);
    assert_eq!(p.personen_angehakt(), [ids[0], ids[1]]);
    klick(&mut app, "Wieder offen");
    melden_ok(&app);
    assert!(app.projekt().unwrap().personen_verschiedene.is_empty());
    assert!(sichtbar(&app, "Noch niemand ist als verschieden markiert."));

    let _ = app.update(Message::Rueckgaengig);
    assert_eq!(app.projekt().unwrap().personen_verschiedene.len(), 1);
    klick(&mut app, "Doch dieselbe Person");
    melden_ok(&app);
    let p = app.projekt().unwrap();
    assert!(p.personen_verschiedene.is_empty());
    assert_eq!(p.personen_erledigt.len(), 1);
}
