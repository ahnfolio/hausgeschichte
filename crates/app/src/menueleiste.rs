//! Menüleiste des Systems unter macOS (oben neben dem Apple-Symbol).
//!
//! Unter macOS stehen Datei, Bearbeiten, Ansicht, Fenster und Hilfe in der Systemleiste; im
//! Fenster bleibt nur „Datei“ für die Datei-Ansicht. Unter Windows und Linux, und falls die
//! Leiste nicht eingerichtet werden konnte, bleibt das Menü im Fenster.

use iced::Subscription;

use crate::aktualisierung::AktualisierungNachricht;
use crate::app::{Message, Workspace};

/// Kennungen aller eigenen Einträge (die Standardeinträge wie „Beenden“ kommen von macOS).
pub const IDS: [&str; 20] = [
    "neu",
    "oeffnen",
    "beispiel",
    "datei-ansicht",
    "tabelle",
    "lesepult",
    "exportieren",
    "tab-schliessen",
    "rueckgaengig",
    "wiederholen",
    "fundstelle-neu",
    "quelle-neu",
    "ansicht-haeuser",
    "ansicht-karte",
    "ansicht-quellen",
    "ansicht-pruefen",
    "standardanordnung",
    "neue-fassung",
    "einstellungen",
    "tastenkuerzel",
];

/// Nachricht der App zu einem Menüeintrag.
pub fn nachricht(id: &str) -> Option<Message> {
    Some(match id {
        "neu" => Message::NeuesProjekt,
        "oeffnen" => Message::Oeffnen,
        "beispiel" => Message::BeispielOeffnen,
        "datei-ansicht" => Message::DateiAnsicht,
        "tabelle" => Message::TabelleImportieren,
        "lesepult" => Message::Lesepult(crate::lesepult::Nachricht::Waehlen),
        "exportieren" => Message::Exportieren,
        "tab-schliessen" => Message::AktivenTabSchliessen,
        "rueckgaengig" => Message::Rueckgaengig,
        "wiederholen" => Message::Wiederholen,
        "fundstelle-neu" => Message::FundstelleNeu,
        "quelle-neu" => Message::QuelleNeu,
        "ansicht-haeuser" => Message::WorkspaceWaehlen(Workspace::Haeuser),
        "ansicht-karte" => Message::WorkspaceWaehlen(Workspace::Karte),
        "ansicht-quellen" => Message::WorkspaceWaehlen(Workspace::Quellen),
        "ansicht-pruefen" => Message::WorkspaceWaehlen(Workspace::Pruefen),
        "standardanordnung" => Message::Anordnung(crate::anordnung::Nachricht::Standard),
        "neue-fassung" => Message::Aktualisierung(AktualisierungNachricht::Suchen),
        "einstellungen" => Message::EinstellungenZeigen,
        "tastenkuerzel" => Message::TastenkuerzelZeigen,
        _ => return None,
    })
}

/// Richtet die Leiste ein (einmal, nur unter macOS und nur auf dem Haupt-Thread).
pub fn einrichten() {
    #[cfg(target_os = "macos")]
    macos::einrichten();
}

/// Baut die eingerichtete Leiste in der neuen Sprache auf.
pub fn sprache_geaendert() {
    #[cfg(target_os = "macos")]
    macos::neu_bauen();
}

/// Steht das Menü in der Systemleiste?
pub fn aktiv() -> bool {
    #[cfg(target_os = "macos")]
    return macos::aktiv();
    #[cfg(not(target_os = "macos"))]
    false
}

/// Passt Rückgängig/Wiederholen und die Projekteinträge an den Zustand der App an.
pub fn zustand(zurueck: Option<&str>, vor: Option<&str>, projekt_offen: bool) {
    #[cfg(target_os = "macos")]
    macos::zustand(zurueck, vor, projekt_offen);
    #[cfg(not(target_os = "macos"))]
    let _ = (zurueck, vor, projekt_offen);
}

/// Menüereignisse als Nachrichten.
pub fn abo() -> Subscription<Message> {
    #[cfg(target_os = "macos")]
    return Subscription::run(macos::strom);
    #[cfg(not(target_os = "macos"))]
    Subscription::none()
}

#[cfg(target_os = "macos")]
mod macos {
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicBool, Ordering};

    use iced::futures::{SinkExt, Stream, StreamExt};
    use muda::accelerator::Accelerator;
    use muda::{AboutMetadata, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};

    use crate::app::Message;

    static AKTIV: AtomicBool = AtomicBool::new(false);

    struct Griffe {
        _menue: Menu,
        zurueck: MenuItem,
        vor: MenuItem,
        /// Einträge, die ein offenes Projekt brauchen.
        projekt: Vec<MenuItem>,
    }

    thread_local! {
        static GRIFFE: RefCell<Option<Griffe>> = const { RefCell::new(None) };
    }

    pub fn aktiv() -> bool {
        AKTIV.load(Ordering::Relaxed)
    }

    fn eintrag(id: &str, text: &str, kuerzel: Option<&str>) -> MenuItem {
        let kuerzel = kuerzel.and_then(|k| k.parse::<Accelerator>().ok());
        MenuItem::with_id(id, text, true, kuerzel)
    }

    pub fn einrichten() {
        if aktiv() || std::thread::current().name() != Some("main") {
            return;
        }
        aufbauen();
    }

    pub fn neu_bauen() {
        if aktiv() && std::thread::current().name() == Some("main") {
            aufbauen();
        }
    }

    fn aufbauen() {
        match bauen() {
            Ok(griffe) => {
                griffe._menue.init_for_nsapp();
                GRIFFE.with(|g| *g.borrow_mut() = Some(griffe));
                AKTIV.store(true, Ordering::Relaxed);
            }
            Err(e) => eprintln!("Menüleiste nicht eingerichtet: {e}"),
        }
    }

    fn bauen() -> muda::Result<Griffe> {
        let trenner = PredefinedMenuItem::separator;
        let ueber = AboutMetadata {
            name: Some("Hausgeschichte".into()),
            version: Some(env!("CARGO_PKG_VERSION").into()),
            comments: Some(tr!("Haus- und Ortsforschung", "House and local history").into()),
            ..Default::default()
        };
        let app = Submenu::with_items(
            "Hausgeschichte",
            true,
            &[
                &PredefinedMenuItem::about(
                    Some(tr!("Über Hausgeschichte", "About Hausgeschichte")),
                    Some(ueber),
                ),
                &trenner(),
                &eintrag(
                    "einstellungen",
                    tr!("Einstellungen …", "Settings …"),
                    Some("CmdOrCtrl+,"),
                ),
                &trenner(),
                &PredefinedMenuItem::services(Some(tr!("Dienste", "Services"))),
                &trenner(),
                &PredefinedMenuItem::hide(Some(tr!(
                    "Hausgeschichte ausblenden",
                    "Hide Hausgeschichte"
                ))),
                &PredefinedMenuItem::hide_others(Some(tr!("Andere ausblenden", "Hide Others"))),
                &PredefinedMenuItem::show_all(Some(tr!("Alle einblenden", "Show All"))),
                &trenner(),
                &PredefinedMenuItem::quit(Some(tr!(
                    "Hausgeschichte beenden",
                    "Quit Hausgeschichte"
                ))),
            ],
        )?;

        let tabelle = eintrag(
            "tabelle",
            tr!("Tabelle importieren …", "Import table …"),
            Some("CmdOrCtrl+Shift+I"),
        );
        let lesepult = eintrag(
            "lesepult",
            tr!("Aus Lesepult einlesen …", "Read in from Lesepult …"),
            None,
        );
        let exportieren = eintrag(
            "exportieren",
            tr!("Für die Website exportieren …", "Export for the website …"),
            None,
        );
        let datei = Submenu::with_items(
            tr!("Datei", "File"),
            true,
            &[
                &eintrag(
                    "neu",
                    tr!("Neues Projekt …", "New project …"),
                    Some("CmdOrCtrl+N"),
                ),
                &eintrag("oeffnen", tr!("Öffnen …", "Open …"), Some("CmdOrCtrl+O")),
                &eintrag("beispiel", tr!("Beispiel öffnen", "Open example"), None),
                &trenner(),
                &eintrag(
                    "datei-ansicht",
                    tr!("Datei-Ansicht", "File view"),
                    Some("CmdOrCtrl+Shift+D"),
                ),
                &trenner(),
                &tabelle,
                &lesepult,
                &exportieren,
                &trenner(),
                &eintrag(
                    "tab-schliessen",
                    tr!("Projekt schließen", "Close project"),
                    Some("CmdOrCtrl+W"),
                ),
            ],
        )?;

        let zurueck = eintrag(
            "rueckgaengig",
            tr!("Rückgängig", "Undo"),
            Some("CmdOrCtrl+Z"),
        );
        let vor = eintrag(
            "wiederholen",
            tr!("Wiederholen", "Redo"),
            Some("CmdOrCtrl+Shift+Z"),
        );
        let fundstelle = eintrag(
            "fundstelle-neu",
            tr!("Neue Fundstelle", "New source entry"),
            Some("CmdOrCtrl+Shift+N"),
        );
        let quelle = eintrag("quelle-neu", tr!("Neue Quelle", "New source"), None);
        let bearbeiten = Submenu::with_items(
            tr!("Bearbeiten", "Edit"),
            true,
            &[&zurueck, &vor, &trenner(), &fundstelle, &quelle],
        )?;

        let ansichten = [
            eintrag(
                "ansicht-haeuser",
                tr!("Häuser", "Houses"),
                Some("CmdOrCtrl+1"),
            ),
            eintrag("ansicht-karte", tr!("Karte", "Map"), Some("CmdOrCtrl+2")),
            eintrag(
                "ansicht-quellen",
                tr!("Quellen", "Sources"),
                Some("CmdOrCtrl+3"),
            ),
            eintrag(
                "ansicht-pruefen",
                tr!("Prüfen", "Review"),
                Some("CmdOrCtrl+4"),
            ),
            eintrag("standardanordnung", crate::anordnung::STANDARD.t(), None),
        ];
        let ansicht = Submenu::with_items(
            tr!("Ansicht", "View"),
            true,
            &[
                &ansichten[0],
                &ansichten[1],
                &ansichten[2],
                &ansichten[3],
                &trenner(),
                &ansichten[4],
                &trenner(),
                &PredefinedMenuItem::fullscreen(Some(tr!("Vollbild", "Full Screen"))),
            ],
        )?;

        let fenster = Submenu::with_items(
            tr!("Fenster", "Window"),
            true,
            &[
                &PredefinedMenuItem::minimize(Some(tr!("Im Dock ablegen", "Minimize"))),
                &PredefinedMenuItem::maximize(Some(tr!("Zoomen", "Zoom"))),
            ],
        )?;
        fenster.set_as_windows_menu_for_nsapp();
        let hilfe = Submenu::with_items(
            tr!("Hilfe", "Help"),
            true,
            &[
                &eintrag(
                    "tastenkuerzel",
                    tr!("Tastenkürzel", "Keyboard shortcuts"),
                    None,
                ),
                &eintrag(
                    "neue-fassung",
                    tr!("Nach neuer Fassung suchen", "Check for new version"),
                    None,
                ),
                &trenner(),
                &PredefinedMenuItem::about(
                    Some(tr!("Über Hausgeschichte", "About Hausgeschichte")),
                    None,
                ),
            ],
        )?;
        hilfe.set_as_help_menu_for_nsapp();

        let menue = Menu::with_items(&[&app, &datei, &bearbeiten, &ansicht, &fenster, &hilfe])?;
        let mut projekt = vec![tabelle, lesepult, exportieren, fundstelle, quelle];
        projekt.extend(ansichten);
        Ok(Griffe {
            _menue: menue,
            zurueck,
            vor,
            projekt,
        })
    }

    pub fn zustand(zurueck: Option<&str>, vor: Option<&str>, projekt_offen: bool) {
        GRIFFE.with(|g| {
            let Some((z, v, projekt)) = g
                .borrow()
                .as_ref()
                .map(|g| (g.zurueck.clone(), g.vor.clone(), g.projekt.clone()))
            else {
                return;
            };
            z.set_enabled(zurueck.is_some());
            z.set_text(match zurueck {
                Some(was) => trf!("Rückgängig: {was}", "Undo: {was}"),
                None => tr!("Rückgängig", "Undo").into(),
            });
            v.set_enabled(vor.is_some());
            v.set_text(match vor {
                Some(was) => trf!("Wiederholen: {was}", "Redo: {was}"),
                None => tr!("Wiederholen", "Redo").into(),
            });
            for e in projekt {
                e.set_enabled(projekt_offen);
            }
        });
    }

    pub fn strom() -> impl Stream<Item = Message> {
        iced::stream::channel(16, async |mut ausgang| {
            let (tx, mut rx) = iced::futures::channel::mpsc::unbounded::<String>();
            std::thread::spawn(move || {
                while let Ok(e) = MenuEvent::receiver().recv() {
                    if tx.unbounded_send(e.id.0).is_err() {
                        break;
                    }
                }
            });
            while let Some(id) = rx.next().await {
                if let Some(m) = super::nachricht(&id) {
                    let _ = ausgang.send(m).await;
                }
            }
        })
    }
}
