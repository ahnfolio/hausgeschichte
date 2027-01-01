//! Zurück nach „Quelle öffnen“ und anderen Sprüngen.

mod gemeinsam;

use gemeinsam::haselbronn;
use hausgeschichte_app::app::{App, Message, PruefArt, Workspace};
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

fn sichtbar(app: &App, text: &str) -> bool {
    simulator(app.view()).find(text).is_ok()
}

/// „Quelle öffnen“, dort weiterklicken, zurück: derselbe Fall mit denselben Häkchen.
#[test]
fn quelle_oeffnen_und_zurueck() {
    for (art, knopf) in [
        (PruefArt::Personen, "Zurück zu Personen"),
        (PruefArt::Namen, "Zurück zu Ähnliche Namen"),
    ] {
        let (_d, mut app) = haselbronn();
        let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
        let _ = app.update(Message::PruefArtWaehlen(art));
        let _ = app.update(Message::PersonenGehe(1));
        let _ = app.update(Message::NamenGehe(1));
        let _ = app.update(Message::PersonenAlleHaken(false));
        let stelle = |app: &App| {
            let p = app.projekt().unwrap();
            (
                p.workspace,
                p.pruef_art,
                p.personen_pos,
                p.personen_spalten(),
                p.personen_haken.clone(),
                p.namens_pos,
            )
        };
        let vorher = stelle(&app);
        assert!(!sichtbar(&app, knopf));
        klick(&mut app, "Quelle öffnen");
        assert_eq!(app.projekt().unwrap().workspace, Workspace::Quellen);
        let andere = app.projekt().unwrap().quellen.last().unwrap().id;
        let _ = app.update(Message::QuelleWaehlen(andere));
        klick(&mut app, knopf);
        assert_eq!(stelle(&app), vorher);
        assert!(!sichtbar(&app, knopf));
    }
}

/// Vom Haus zu den ähnlichen Personen, weiter zur Quelle und denselben Weg zurück.
#[test]
fn mehrere_schritte_zurueck() {
    let (_d, mut app) = haselbronn();
    app.haus_oeffnen("102");
    let h = app.projekt().unwrap().haus.as_ref().unwrap();
    let n = h.quellen[0].fundstellen[0].nennungen[0].clone();
    let _ = app.update(Message::NennungWaehlen(n.ereignis_id));
    let person = app
        .projekt()
        .unwrap()
        .herkunft_person
        .as_ref()
        .map(|a| a.id);
    assert!(person.is_some());
    let _ = app.update(Message::PersonenFokus(person));
    let (quelle, fundstelle) = {
        let p = app.projekt().unwrap();
        (p.quellen[0].id, p.pruef_liste[0].id)
    };
    let _ = app.update(Message::QuelleOeffnen { quelle, fundstelle });
    klick(&mut app, "Zurück zu Personen");
    let p = app.projekt().unwrap();
    assert_eq!(
        (p.workspace, p.pruef_art, p.personen_fokus),
        (Workspace::Pruefen, PruefArt::Personen, person)
    );
    klick(&mut app, "Zurück zum Haus");
    let p = app.projekt().unwrap();
    assert_eq!(p.workspace, Workspace::Haeuser);
    assert_eq!(p.haus.as_ref().unwrap().nr, "102");
    assert_eq!(p.auswahl, Some(n.ereignis_id));
    assert_eq!(p.herkunft_person.as_ref().map(|a| a.id), person);
    assert!(p.zurueck.is_empty());
}

/// Von einer Hausnummer in der Quelle zurück zur Quelle, auch wenn man dort weitergeht.
#[test]
fn aus_der_quelle_zum_haus_und_zurueck() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Quellen));
    let quelle = app.projekt().unwrap().quellen[2].id;
    let _ = app.update(Message::QuelleWaehlen(quelle));
    let _ = app.update(Message::HausOeffnen("102".into()));
    let _ = app.update(Message::HausOeffnen("103".into()));
    assert_eq!(app.projekt().unwrap().zurueck.len(), 1);
    klick(&mut app, "Zurück zur Quelle");
    let p = app.projekt().unwrap();
    assert_eq!(
        (p.workspace, p.quelle_gewaehlt),
        (Workspace::Quellen, Some(quelle))
    );
}

/// Die Suche führt auch von Haus zu Haus; „Suchen“ per Eingabetaste zählt nur einmal.
#[test]
fn suche_und_zurueck() {
    let (_d, mut app) = haselbronn();
    app.haus_oeffnen("102");
    let _ = app.update(Message::Suche("103".into()));
    let _ = app.update(Message::SucheAbschicken);
    let p = app.projekt().unwrap();
    assert_ne!(p.haus.as_ref().unwrap().nr, "102");
    assert_eq!(p.zurueck.len(), 1);
    klick(&mut app, "Zurück zum Haus");
    assert_eq!(app.projekt().unwrap().haus.as_ref().unwrap().nr, "102");
}

/// Wer den Bereich selbst wählt, beginnt neu; eine offene Maske geht nicht verloren.
#[test]
fn bereichswahl_und_offene_maske() {
    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Quellen));
    let _ = app.update(Message::HausOeffnen("102".into()));
    let _ = app.update(Message::FundstelleNeu);
    assert!(!sichtbar(&app, "Zurück zur Quelle"));
    let _ = app.update(Message::Zurueck);
    assert!(app.projekt().unwrap().erfassung.is_some());
    let _ = app.update(Message::ErfAbbrechen);
    assert!(sichtbar(&app, "Zurück zur Quelle"));
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Karte));
    assert!(app.projekt().unwrap().zurueck.is_empty());
}

/// Nach „Zurück“ steht auch der Scrollbereich wieder, wo er war.
#[test]
fn scrollt_wieder_hin() {
    use iced::advanced::widget::operation::{Operation, Outcome};
    use iced::advanced::widget::{Id, operation};
    use iced::mouse::{Event as Maus, ScrollDelta};
    use iced::{Event, Point, Rectangle, Vector};
    use iced_runtime::user_interface::{Cache, UserInterface};

    /// Wie weit der Bereich mit dieser Kennung gescrollt ist.
    struct Lage(Id, Option<f32>);
    impl Operation for Lage {
        fn traverse(&mut self, f: &mut dyn FnMut(&mut dyn Operation)) {
            f(self);
        }
        fn scrollable(
            &mut self,
            id: Option<&Id>,
            _bounds: Rectangle,
            _inhalt: Rectangle,
            verschoben: Vector,
            _state: &mut dyn operation::Scrollable,
        ) {
            if id == Some(&self.0) {
                self.1 = Some(verschoben.y);
            }
        }
        fn finish(&self) -> Outcome<()> {
            Outcome::None
        }
    }

    let (_d, mut app) = haselbronn();
    let _ = app.update(Message::WorkspaceWaehlen(Workspace::Pruefen));
    let _ = app.update(Message::PruefArtWaehlen(PruefArt::Personen));
    let groesse = iced::Size::new(1200.0, 500.0);
    let mut renderer = iced::futures::executor::block_on(
        <iced::Renderer as iced::advanced::renderer::Headless>::new(
            hausgeschichte_app::stil::SANS,
            14.0.into(),
            Some("tiny-skia"),
        ),
    )
    .unwrap();

    // so baut iced die Oberfläche nach jeder Nachricht neu, der Zustand bleibt im Cache
    let mut cache = Cache::default();
    let mitte = iced::mouse::Cursor::Available(Point::new(800.0, 420.0));
    let n = {
        let mut ui = UserInterface::build(app.view(), groesse, cache, &mut renderer);
        let mut n: Vec<Message> = Vec::new();
        let rad = Event::Mouse(Maus::WheelScrolled {
            delta: ScrollDelta::Pixels { x: 0.0, y: -120.0 },
        });
        let _ = ui.update(
            &[
                Event::Mouse(Maus::CursorMoved {
                    position: Point::new(800.0, 420.0),
                }),
                rad,
            ],
            mitte,
            &mut renderer,
            &mut iced::advanced::clipboard::Null,
            &mut n,
        );
        cache = ui.into_cache();
        n
    };
    for m in n {
        let _ = app.update(m);
    }
    let vorher = app.projekt().unwrap().gerollt["personen"];
    assert!(vorher.y > 50.0, "{vorher:?}");

    let (quelle, fundstelle) = {
        let p = app.projekt().unwrap();
        (p.quellen[0].id, p.pruef_liste[0].id)
    };
    let _ = app.update(Message::QuelleOeffnen { quelle, fundstelle });
    cache = UserInterface::build(app.view(), groesse, cache, &mut renderer).into_cache();

    let task = app.update(Message::Zurueck);
    let mut ui = UserInterface::build(app.view(), groesse, cache, &mut renderer);
    let mut strom = iced_runtime::task::into_stream(task).unwrap();
    while let Some(a) =
        iced::futures::executor::block_on(iced::futures::StreamExt::next(&mut strom))
    {
        if let iced_runtime::Action::Widget(mut o) = a {
            ui.operate(&renderer, o.as_mut());
        }
    }
    let mut lage = Lage(Id::new("personen"), None);
    ui.operate(&renderer, &mut lage);
    assert_eq!(lage.1, Some(vorher.y));
}
