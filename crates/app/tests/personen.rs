//! Prüfen › Personen: Paare ähnlicher Personen in verschiedenen Häusern entscheiden, und die
//! Herkunft-Leiste mit „Auch genannt in“.

mod gemeinsam;

use gemeinsam::haselbronn;
use hausgeschichte_app::app::{App, Message, PaarFilter, PruefArt, Workspace};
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

/// Zahl der Paare in der Arbeitsliste (mit Filter).
fn paare(app: &App) -> usize {
    app.projekt().unwrap().personen_sichtbar().len()
}

/// Das gewählte Paar: (frühere, spätere) Person.
fn paar(app: &App) -> (i64, i64) {
    let p = app.projekt().unwrap();
    let v = p.personen_sichtbar();
    let x = v[p.personen_pos];
    (x.a.id, x.b.id)
}

fn personen() -> (tempfile::TempDir, App, usize) {
    let (d, mut app) = haselbronn();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    klick(&mut app, "Personen");
    let p = app.projekt().unwrap();
    assert_eq!(p.pruef_art, PruefArt::Personen);
    let n = paare(&app);
    assert!(n > 20, "Haselbronn hat Paare über Häuser hinweg: {n}");
    (d, app, n)
}

#[test]
fn umschalten_auf_personen() {
    let (_d, app, _) = personen();
    for text in [
        "Dieselbe Person",
        "Vater → Sohn",
        "umdrehen",
        "Verschiedene Personen",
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
        let k =
            |x: &hausgeschichte_app::personen::PersonenPaar| (x.hinweis.staerke(), x.haeufigkeit);
        assert!(k(w[0]) <= k(w[1]), "{:?} vor {:?}", k(w[0]), k(w[1]));
    }
    // beide Personen des ersten Paares stehen als Karte da
    let (a, b) = paar(&app);
    assert_eq!(p.personen_ansichten.len(), 2);
    assert_eq!(p.personen_ansichten[0].id, a);
    assert_eq!(p.personen_ansichten[1].id, b);
}

#[test]
fn dieselbe_person_und_rueckgaengig() {
    let (_d, mut app, n) = personen();
    let (a, b) = paar(&app);
    klick(&mut app, "Dieselbe Person");
    let p = app.projekt().unwrap();
    assert!(paare(&app) < n, "{} von {n}", paare(&app));
    assert_eq!(p.rueckgaengig_text(), Some("Personen zusammenführen"));
    let ueber = [a, b].map(|id| p.projekt.person_ansicht(id).unwrap().is_some());
    assert_eq!(ueber.iter().filter(|x| **x).count(), 1, "eine bleibt");
    let m = app.meldung.as_ref().unwrap();
    assert!(!m.fehler && m.text.contains("zusammengeführt"), "{m:?}");
    // die Liste ist beim nächsten Paar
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
    klick(&mut app, "Verschiedene Personen");
    let p = app.projekt().unwrap();
    assert_eq!(paare(&app), n - 1);
    assert_eq!(p.rueckgaengig_text(), Some("Als verschieden markieren"));
    assert!(
        p.personen_paare
            .iter()
            .all(|x| (x.a.id, x.b.id) != (a, b) && (x.a.id, x.b.id) != (b, a))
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
        x.hinweis
            .einschaetzungen
            .iter()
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
    let sohn = app.projekt().unwrap().personen_paare[0].b.id;
    let sohn = if sohn == person {
        app.projekt().unwrap().personen_paare[0].a.id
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
    assert_eq!(paare(&app), n);
    assert!(
        p.personen_sichtbar()
            .iter()
            .all(|x| x.a.id == a || x.b.id == a)
    );
    // der Fokus lässt sich aufheben
    klick(&mut app, "Alle Personen zeigen");
    assert_eq!(app.projekt().unwrap().personen_fokus, None);
}
