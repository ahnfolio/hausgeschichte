//! Bereiche am Griff verschieben, eigene Fenster, Schieber, Merken in den Einstellungen.

mod gemeinsam;

use gemeinsam::haselbronn;
use hausgeschichte_app::anordnung::{Bereich, FensterArt, Nachricht as N, Seite, Sicht};
use hausgeschichte_app::app::{App, Message, Workspace};
use iced::{Event, Point, Size, mouse, window};
use iced_test::Simulator;

const FENSTER: Size = Size::new(1400.0, 900.0);

fn tu(app: &mut App, n: N) {
    let _ = app.update(Message::Anordnung(n));
}

/// Greift die Zeile mit `name`, zieht nach `nach` und lässt los.
fn ziehen(app: &mut App, name: &str, nach: Point) {
    let nachrichten: Vec<Message> = {
        let mut ui = Simulator::with_size(iced::Settings::default(), FENSTER, app.view());
        let von = { ui.find(name).unwrap().visible_bounds().unwrap().center() };
        let mitte = Point::new((von.x + nach.x) / 2.0, (von.y + nach.y) / 2.0);
        ui.point_at(von);
        let _ = ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Left,
        ))]);
        for position in [mitte, nach] {
            ui.point_at(position);
            let _ = ui.simulate([Event::Mouse(mouse::Event::CursorMoved { position })]);
        }
        let _ = ui.simulate([Event::Mouse(mouse::Event::ButtonReleased(
            mouse::Button::Left,
        ))]);
        ui.into_messages().collect()
    };
    for m in nachrichten {
        let _ = app.update(m);
    }
}

fn spalten(app: &App, s: Sicht) -> Vec<Vec<Bereich>> {
    app.anordnung(s).spalten.clone()
}

fn mit_quellen() -> (tempfile::TempDir, App) {
    let (d, mut app) = haselbronn();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Quellen));
    (d, app)
}

#[test]
fn am_griff_verschieben_und_zurueck() {
    use Bereich::{Liste, Mitte};
    let (_d, mut app) = mit_quellen();
    assert_eq!(spalten(&app, Sicht::Quellen), [[Liste], [Mitte]]);
    ziehen(&mut app, "Quelle", Point::new(60.0, 300.0));
    assert_eq!(spalten(&app, Sicht::Quellen), [[Mitte], [Liste]]);
    ziehen(&mut app, "Quelle", Point::new(1300.0, 800.0));
    assert_eq!(spalten(&app, Sicht::Quellen), [[Liste, Mitte]]);
    // jede Ansicht hat ihre eigene Anordnung
    assert_eq!(spalten(&app, Sicht::Pruefen).len(), 3);
    tu(&mut app, N::Standard);
    assert_eq!(spalten(&app, Sicht::Quellen), [[Liste], [Mitte]]);
}

#[test]
fn eigenes_fenster_und_menue() {
    let (_d, mut app) = mit_quellen();
    ziehen(&mut app, "Quelle", Point::new(1000.0, 5000.0)); // aus dem Fenster heraus
    let id = app.fenster_id(Bereich::Mitte).expect("eigenes Fenster");
    assert_eq!(app.anordnung(Sicht::Quellen).fenster.len(), 1);
    // das Hauptfenster behält die Liste, das eigene zeigt die Quelle
    let da = |app: &App, id: Option<window::Id>, text: &str| {
        let ansicht = id.map_or_else(|| app.view(), |id| app.ansicht_von(id));
        iced_test::simulator(ansicht).find(text).is_ok()
    };
    assert!(!da(&app, None, "Fundstellen"));
    assert!(da(&app, Some(id), "Fundstellen"));
    assert!(app.titel_von(id).starts_with("Quelle – "));
    // andere Ansicht: Das Fenster geht zu und kommt mit ihr wieder
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    assert!(app.fenster_id(Bereich::Mitte).is_none());
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Quellen));
    let id = app.fenster_id(Bereich::Mitte).unwrap();
    // Lage und Größe werden gemerkt
    let _ = app.update(Message::Fenster(
        id,
        FensterArt::Groesse(Size::new(700.0, 650.0)),
    ));
    let l = app.anordnung(Sicht::Quellen).fenster[&Bereich::Mitte];
    assert_eq!((l.breite, l.hoehe), (700.0, 650.0));
    // Schließen gibt den Bereich zurück
    let _ = app.update(Message::FensterSchliessen(id));
    assert!(app.fenster_id(Bereich::Mitte).is_none());
    assert!(da(&app, None, "Fundstellen"));
    // ein Klick auf den Namen öffnet das Menü, Esc schließt es
    let _ = app.update(Message::Anordnung(N::Menue(Some(Bereich::Mitte))));
    assert!(da(&app, None, "Eigenes Fenster"));
    let _ = app.update(Message::MenueSchliessen);
    assert!(!da(&app, None, "Eigenes Fenster"));
}

#[test]
fn der_letzte_bereich_bleibt() {
    let (_d, mut app) = mit_quellen();
    let loesen = |bereich| N::Loesen {
        bereich,
        punkt: None,
        groesse: None,
    };
    tu(&mut app, loesen(Bereich::Liste));
    tu(&mut app, loesen(Bereich::Mitte));
    assert!(app.fenster_id(Bereich::Mitte).is_none());
    let meldung = &app.meldung.as_ref().unwrap().text;
    assert!(meldung.contains("bleibt immer im Hauptfenster"));
}

/// Steht nur noch da, was gerade nichts zeigt, führt ein Knopf zurück.
#[test]
fn leeres_hauptfenster_bietet_zurueckholen() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::HausOeffnen("55".into()));
    tu(
        &mut app,
        N::Loesen {
            bereich: Bereich::Mitte,
            punkt: None,
            groesse: None,
        },
    );
    let nachrichten: Vec<Message> = {
        let mut ui = iced_test::simulator(app.view());
        ui.click("Zurückholen").unwrap();
        ui.into_messages().collect()
    };
    for m in nachrichten {
        let _ = app.update(m);
    }
    assert!(iced_test::simulator(app.view()).find("Haus 55").is_ok());
}

#[test]
fn anordnung_steht_in_den_einstellungen() {
    let (d, mut app) = mit_quellen();
    tu(
        &mut app,
        N::Stellen {
            bereich: Bereich::Liste,
            an: Bereich::Mitte,
            seite: Seite::Rechts,
        },
    );
    let datei = d.path().join("einstellungen.json");
    let neu = hausgeschichte_app::aktualisierung::einstellungen::laden(&datei).unwrap();
    assert_eq!(
        neu.anordnung.von(Sicht::Quellen).spalten,
        [[Bereich::Mitte], [Bereich::Liste]]
    );
}
