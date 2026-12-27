//! Menüleiste des Systems unter macOS (oben neben dem Apple-Symbol).
//!
//! Unter macOS stehen Datei, Bearbeiten, Ansicht, Fenster und Hilfe in der Systemleiste; im
//! Fenster bleibt nur „Datei“ für die Datei-Ansicht. Unter Windows und Linux, und falls die
//! Leiste nicht eingerichtet werden konnte, bleibt das Menü im Fenster.

use iced::Subscription;

use crate::aktualisierung::AktualisierungNachricht;
use crate::app::{Message, Workspace};

/// Kennungen aller eigenen Einträge (die Standardeinträge wie „Beenden“ kommen von macOS).
pub const IDS: [&str; 17] = [
    "neu",
    "oeffnen",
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
    "neue-fassung",
    "beim-start-nachsehen",
];

/// Nachricht der App zu einem Menüeintrag.
pub fn nachricht(id: &str) -> Option<Message> {
    Some(match id {
        "neu" => Message::NeuesProjekt,
        "oeffnen" => Message::Oeffnen,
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
        "neue-fassung" => Message::Aktualisierung(AktualisierungNachricht::Suchen),
        "beim-start-nachsehen" => {
            Message::Aktualisierung(AktualisierungNachricht::BeimStartUmschalten)
        }
        _ => return None,
    })
}

/// Richtet die Leiste ein (einmal, nur unter macOS und nur auf dem Haupt-Thread).
pub fn einrichten() {
    #[cfg(target_os = "macos")]
    macos::einrichten();
}

/// Steht das Menü in der Systemleiste?
pub fn aktiv() -> bool {
    #[cfg(target_os = "macos")]
    return macos::aktiv();
    #[cfg(not(target_os = "macos"))]
    false
}

/// Passt Rückgängig/Wiederholen und die Projekteinträge an den Zustand der App an.
pub fn zustand(
    zurueck: Option<&str>,
    vor: Option<&str>,
    projekt_offen: bool,
    sucht_beim_start: bool,
) {
    #[cfg(target_os = "macos")]
    macos::zustand(zurueck, vor, projekt_offen, sucht_beim_start);
    #[cfg(not(target_os = "macos"))]
    let _ = (zurueck, vor, projekt_offen, sucht_beim_start);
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
    use muda::{
        AboutMetadata, CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu,
    };

    use crate::app::Message;

    static AKTIV: AtomicBool = AtomicBool::new(false);

    struct Griffe {
        _menue: Menu,
        zurueck: MenuItem,
        vor: MenuItem,
        /// Einträge, die ein offenes Projekt brauchen.
        projekt: Vec<MenuItem>,
        beim_start: CheckMenuItem,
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
            comments: Some("Haus- und Ortsforschung".into()),
            ..Default::default()
        };
        let app = Submenu::with_items(
            "Hausgeschichte",
            true,
            &[
                &PredefinedMenuItem::about(Some("Über Hausgeschichte"), Some(ueber)),
                &trenner(),
                &PredefinedMenuItem::services(Some("Dienste")),
                &trenner(),
                &PredefinedMenuItem::hide(Some("Hausgeschichte ausblenden")),
                &PredefinedMenuItem::hide_others(Some("Andere ausblenden")),
                &PredefinedMenuItem::show_all(Some("Alle einblenden")),
                &trenner(),
                &PredefinedMenuItem::quit(Some("Hausgeschichte beenden")),
            ],
        )?;

        let tabelle = eintrag(
            "tabelle",
            "Tabelle importieren …",
            Some("CmdOrCtrl+Shift+I"),
        );
        let lesepult = eintrag("lesepult", "Aus Lesepult einlesen …", None);
        let exportieren = eintrag("exportieren", "Für die Website exportieren …", None);
        let datei = Submenu::with_items(
            "Datei",
            true,
            &[
                &eintrag("neu", "Neues Projekt …", Some("CmdOrCtrl+N")),
                &eintrag("oeffnen", "Öffnen …", Some("CmdOrCtrl+O")),
                &trenner(),
                &eintrag("datei-ansicht", "Datei-Ansicht", Some("CmdOrCtrl+Shift+D")),
                &trenner(),
                &tabelle,
                &lesepult,
                &exportieren,
                &trenner(),
                &eintrag("tab-schliessen", "Projekt schließen", Some("CmdOrCtrl+W")),
            ],
        )?;

        let zurueck = eintrag("rueckgaengig", "Rückgängig", Some("CmdOrCtrl+Z"));
        let vor = eintrag("wiederholen", "Wiederholen", Some("CmdOrCtrl+Shift+Z"));
        let fundstelle = eintrag(
            "fundstelle-neu",
            "Neue Fundstelle",
            Some("CmdOrCtrl+Shift+N"),
        );
        let quelle = eintrag("quelle-neu", "Neue Quelle", None);
        let bearbeiten = Submenu::with_items(
            "Bearbeiten",
            true,
            &[&zurueck, &vor, &trenner(), &fundstelle, &quelle],
        )?;

        let ansichten = [
            eintrag("ansicht-haeuser", "Häuser", Some("CmdOrCtrl+1")),
            eintrag("ansicht-karte", "Karte", Some("CmdOrCtrl+2")),
            eintrag("ansicht-quellen", "Quellen", Some("CmdOrCtrl+3")),
            eintrag("ansicht-pruefen", "Prüfen", Some("CmdOrCtrl+4")),
        ];
        let ansicht = Submenu::with_items(
            "Ansicht",
            true,
            &[
                &ansichten[0],
                &ansichten[1],
                &ansichten[2],
                &ansichten[3],
                &trenner(),
                &PredefinedMenuItem::fullscreen(Some("Vollbild")),
            ],
        )?;

        let fenster = Submenu::with_items(
            "Fenster",
            true,
            &[
                &PredefinedMenuItem::minimize(Some("Im Dock ablegen")),
                &PredefinedMenuItem::maximize(Some("Zoomen")),
            ],
        )?;
        fenster.set_as_windows_menu_for_nsapp();
        let beim_start = CheckMenuItem::with_id(
            "beim-start-nachsehen",
            "Beim Start nach neuer Fassung suchen",
            true,
            true,
            None,
        );
        let hilfe = Submenu::with_items(
            "Hilfe",
            true,
            &[
                &eintrag("neue-fassung", "Nach neuer Fassung suchen", None),
                &beim_start,
                &trenner(),
                &PredefinedMenuItem::about(Some("Über Hausgeschichte"), None),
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
            beim_start,
        })
    }

    pub fn zustand(
        zurueck: Option<&str>,
        vor: Option<&str>,
        projekt_offen: bool,
        sucht_beim_start: bool,
    ) {
        GRIFFE.with(|g| {
            let Some(g) = g.borrow().as_ref().map(|g| {
                (
                    g.zurueck.clone(),
                    g.vor.clone(),
                    g.projekt.clone(),
                    g.beim_start.clone(),
                )
            }) else {
                return;
            };
            let (z, v, projekt, beim_start) = g;
            // macOS setzt den Haken beim Klick selbst; hier gilt der Zustand der App.
            beim_start.set_checked(sucht_beim_start);
            z.set_enabled(zurueck.is_some());
            z.set_text(match zurueck {
                Some(was) => format!("Rückgängig: {was}"),
                None => "Rückgängig".into(),
            });
            v.set_enabled(vor.is_some());
            v.set_text(match vor {
                Some(was) => format!("Wiederholen: {was}"),
                None => "Wiederholen".into(),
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
