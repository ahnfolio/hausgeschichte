//! Datei-Ansicht: Aktionen links, das offene Projekt und „Zuletzt geöffnet“ rechts.
//!
//! Der Aufbau kommt aus [`gestalt::start`] und ist derselbe wie im Lesepult. Erklärungen,
//! Tastenkürzel und Ordner stehen nur im Tooltip.

use iced::Element;

use gestalt::start::aktion;
use gestalt::{pfad, stil};

use crate::app::{App, Message, ProjektTab};
use crate::{hilfe, menueleiste};

pub fn datei_ansicht(app: &App) -> Element<'_, Message> {
    // über einem Projekt-Tab gilt alles für dieses Projekt
    let projekt = app.projekt();
    let zurueck = projekt.map(|p| {
        gestalt::start::zurueck(
            trf!("Zurück zu {}", "Back to {}", p.name),
            hilfe::ESC.0.t(),
            Message::ZurueckZumProjekt,
        )
    });
    let mut aktionen = vec![
        aktion(
            pfad::PLUS,
            hilfe::NEU.1.t(),
            tr!(
                "Ein leerer Ort. Häuser, Quellen und eine Karte kommen danach dazu.",
                "An empty place. Houses, sources and a map are added later."
            ),
            Some(Message::NeuesProjekt),
        ),
        aktion(
            pfad::ORDNER,
            hilfe::OEFFNEN.1.t(),
            tr!("Eine Projektdatei öffnen", "Open a project file"),
            Some(Message::Oeffnen),
        ),
        aktion(
            pfad::HAUS,
            tr!("Beispiel öffnen", "Open example"),
            tr!(
                "Ein erfundenes Dorf zum Ausprobieren. Du arbeitest in einer eigenen Kopie.",
                "An invented village to try things out. You work in your own copy."
            ),
            Some(Message::BeispielOeffnen),
        ),
    ];
    if projekt.is_some() {
        aktionen.extend([
            aktion(
                pfad::TABELLE,
                tr!("Tabelle importieren …", "Import table …"),
                tr!(
                    "Eine Abschrift oder Liste (.ods, .xlsx, .csv) als neue Quelle",
                    "A transcript or list (.ods, .xlsx, .csv) as a new source"
                ),
                Some(Message::TabelleImportieren),
            ),
            aktion(
                pfad::LADEN,
                tr!("Aus Lesepult einlesen …", "Read in from Lesepult …"),
                tr!(
                    "Aufbereitete Einträge aus einer Übergabe des Lesepults",
                    "Prepared entries from a Lesepult handover"
                ),
                Some(Message::Lesepult(crate::lesepult::Nachricht::Waehlen)),
            ),
            aktion(
                pfad::KARTE,
                tr!("Karte importieren …", "Import map …"),
                tr!(
                    "Ein Plan als SVG oder ein Scan als PNG oder JPG",
                    "A plan as SVG or a scan as PNG or JPG"
                ),
                Some(Message::KarteImportieren),
            ),
            aktion(
                pfad::EXPORT,
                tr!("Für die Website exportieren …", "Export for the website …"),
                tr!(
                    "Alle Häuser mit ihren Besitzern als eine Datei (.json)",
                    "All houses with their owners as one file (.json)"
                ),
                Some(Message::Exportieren),
            ),
            aktion(
                pfad::KREUZ,
                hilfe::SCHLIESSEN.1.t(),
                tr!("Den Tab des Projekts schließen", "Close the project’s tab"),
                Some(Message::AktivenTabSchliessen),
            ),
        ]);
    } else {
        aktionen.push(aktion(
            pfad::TABELLE,
            tr!("Neu aus einer Tabelle …", "New from a table …"),
            tr!("Eine Abschrift oder Liste (.ods, .xlsx, .csv) wird die erste Quelle. Die Zellinger Brandkataster erkennt die App selbst.", "A transcript or list (.ods, .xlsx, .csv) becomes the first source. The app recognizes the Zellingen fire insurance registers by itself."),
            Some(Message::NeuAusTabelle),
        ));
    }
    // Unter macOS stehen die Einstellungen im Menü „Hausgeschichte“ der Systemleiste.
    if !menueleiste::aktiv() {
        aktionen.push(aktion(
            pfad::RASTER,
            hilfe::EINSTELLUNGEN.1.t(),
            tr!("Sprache, neue Fassungen", "Language, new versions"),
            Some(Message::EinstellungenZeigen),
        ));
    }

    let mut karten = Vec::new();
    if let Some(p) = projekt {
        karten.push(projekt_karte(p));
    }
    let projekte = app
        .zuletzt
        .iter()
        .map(|pfad| gestalt::start::Zuletzt {
            name: pfad
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
            ort: Some(pfad.display().to_string()),
            nachricht: Message::ZuletztOeffnen(pfad.clone()),
        })
        .collect();
    karten.push(gestalt::start::zuletzt(
        pfad::HAUS,
        stil::ROT,
        None,
        projekte,
    ));
    gestalt::start::ansicht("Hausgeschichte", zurueck, aktionen, karten)
}

/// Karte des offenen Projekts: Name, Speicherort (Tooltip), Umfang.
fn projekt_karte(p: &ProjektTab) -> Element<'_, Message> {
    let wort =
        |n: usize, eins: &'static str, mehr: &'static str| (n, if n == 1 { eins } else { mehr });
    let ort = p.pfad.display().to_string();
    if p.haeuser.is_empty() && p.quellen.is_empty() {
        return gestalt::start::projekt(
            p.name.as_str(),
            ort,
            vec![],
            Some(tr!(
                "Das Projekt ist noch leer. Links unter „Tabelle importieren …“ kommt die erste Quelle hinein, oder von Hand über Häuser › Neue Fundstelle.",
                "The project is still empty. “Import table …” on the left brings in the first source, or add one by hand with Houses › New source entry."
            )),
        );
    }
    let zahlen = vec![
        wort(
            p.haeuser.len(),
            tr!("Haus", "house"),
            tr!("Häuser", "houses"),
        ),
        wort(
            p.quellen.len(),
            tr!("Quelle", "source"),
            tr!("Quellen", "sources"),
        ),
        (p.pruefen as usize, tr!("zu prüfen", "to review")),
    ];
    gestalt::start::projekt(p.name.as_str(), ort, zahlen, None)
}
