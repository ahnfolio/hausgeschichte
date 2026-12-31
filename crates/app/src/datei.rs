//! Datei-Aktionen: neues Projekt, öffnen, Vorlage importieren, für die Website exportieren.
//!
//! Die Dialoge laufen als `Task` über `rfd`; ihr Ergebnis kommt als `…Gewaehlt`-Nachricht
//! zurück. So lässt sich alles Weitere ohne Dialog testen.

use std::path::{Path, PathBuf};

use iced::Task;

use crate::app::{App, Message, ProjektTab, Tab};
use crate::{beispiel, zuletzt};

const ENDUNG: &str = "hausgeschichte";

fn mit_endung(pfad: PathBuf, endung: &str) -> PathBuf {
    if pfad.extension().is_some_and(|e| e == endung) {
        pfad
    } else {
        pfad.with_extension(endung)
    }
}

/// Verarbeitet alle Datei-Nachrichten.
pub fn update(app: &mut App, m: Message) -> Task<Message> {
    match m {
        Message::NeuesProjekt => {
            app.tabelle_nach_neu = false;
            dialog_neu()
        }
        Message::NeuAusTabelle => {
            app.tabelle_nach_neu = true;
            dialog_neu()
        }
        Message::NeuesProjektGewaehlt(Some(pfad)) => {
            let pfad = mit_endung(pfad, ENDUNG);
            match kern::Projekt::neu(&pfad).and_then(|p| ProjektTab::mit(&pfad, p)) {
                Ok(tab) => {
                    tab_hinzufuegen(app, tab);
                    if std::mem::take(&mut app.tabelle_nach_neu) {
                        app.melden(
                            tr!("Projekt angelegt. Wähle jetzt die Tabelle (.ods, .xlsx oder .csv), oder alle Brandkataster-Abschriften auf einmal.", "Project created. Now choose the table (.ods, .xlsx or .csv), or all fire insurance register (Brandkataster) transcripts at once."),
                            false,
                        );
                        return dialog_tabelle();
                    }
                }
                Err(e) => app.melden(e.to_string(), true),
            }
            Task::none()
        }
        Message::Oeffnen => Task::perform(
            async {
                rfd::AsyncFileDialog::new()
                    .set_title(tr!("Projektdatei öffnen", "Open project file"))
                    .add_filter("Hausgeschichte", &[ENDUNG])
                    .pick_file()
                    .await
                    .map(|h| h.path().to_path_buf())
            },
            Message::OeffnenGewaehlt,
        ),
        Message::OeffnenGewaehlt(Some(pfad)) | Message::ZuletztOeffnen(pfad) => {
            oeffnen(app, &pfad);
            Task::none()
        }
        Message::BeispielOeffnen => {
            match beispiel::kopie(&app.beispiel_ordner) {
                Ok(k) if oeffnen(app, &k.pfad) => app.melden(beispiel_meldung(&k), false),
                Ok(_) => {}
                Err(e) => app.melden(e, true),
            }
            Task::none()
        }
        Message::TabelleImportieren => dialog_tabelle(),
        Message::TabelleGewaehlt(Some(dateien)) => {
            app.datei_offen = false;
            if import_tabelle::brandkataster(&dateien) {
                return update(app, Message::VorlageGewaehlt(Some(dateien)));
            }
            if dateien.len() != 1 {
                app.melden(
                    tr!("Bitte eine Tabelle wählen. Mehrere Dateien auf einmal gehen nur bei den Brandkataster-Abschriften.", "Please choose one table. Several files at once only work with the fire insurance register (Brandkataster) transcripts."),
                    true,
                );
                return Task::none();
            }
            match crate::tabelle::starten(app, &dateien[0]) {
                Ok(()) => {}
                Err(e) => app.melden(e, true),
            }
            Task::none()
        }
        Message::VorlageGewaehlt(Some(dateien)) => {
            let Some(p) = app.projekt_mut() else {
                return Task::none();
            };
            let ergebnis = p.aendern(
                tr!(
                    "Brandkataster importieren",
                    "Import fire insurance register (Brandkataster)"
                ),
                |pr| import_brandkataster::import::importieren(pr, &dateien),
            );
            match ergebnis {
                Ok(z) => {
                    app.datei_offen = false;
                    let Some(p) = app.projekt_mut() else {
                        return Task::none();
                    };
                    let fundstellen: u64 = z.fundstellen_je_quelle.iter().map(|q| q.1).sum();
                    let pruefen: u64 = z.fundstellen_je_quelle.iter().map(|q| q.2).sum();
                    let text = trf!(
                        "Brandkataster erkannt und importiert: {} Fundstellen aus {} Quellen, {} Häuser, {} Personen. {} Fundstellen sind zu prüfen.",
                        "Fire insurance register (Brandkataster) detected and imported: {} entries from {} sources, {} houses, {} persons. {} entries need review.",
                        crate::anzeige::tausender(fundstellen),
                        z.fundstellen_je_quelle.len(),
                        crate::anzeige::tausender(z.haeuser),
                        crate::anzeige::tausender(z.personen),
                        crate::anzeige::tausender(pruefen)
                    );
                    if let Err(e) = p.neu_laden() {
                        app.melden(e.to_string(), true);
                    } else {
                        app.melden(text, false);
                    }
                }
                Err(e) => app.melden(e.to_string(), true),
            }
            Task::none()
        }
        Message::Exportieren => {
            let vorschlag = app
                .projekt()
                .map(|p| format!("{}.json", p.name.to_lowercase()))
                .unwrap_or_else(|| "haeuser.json".into());
            Task::perform(
                async move {
                    rfd::AsyncFileDialog::new()
                        .set_title(tr!("Für die Website exportieren", "Export for the website"))
                        .set_file_name(vorschlag)
                        .add_filter("JSON", &["json"])
                        .save_file()
                        .await
                        .map(|h| h.path().to_path_buf())
                },
                Message::ExportGewaehlt,
            )
        }
        Message::ExportGewaehlt(Some(ziel)) => {
            let ziel = mit_endung(ziel, "json");
            let Some(p) = app.projekt() else {
                return Task::none();
            };
            let ergebnis = p
                .projekt
                .exportieren(&kern::export::jetzt())
                .map_err(|e| e.to_string())
                .and_then(|e| {
                    let n = e.haeuser.len();
                    std::fs::write(&ziel, kern::als_json(&e))
                        .map(|_| n)
                        .map_err(|e| e.to_string())
                });
            match ergebnis {
                Ok(n) => {
                    app.datei_offen = false;
                    app.melden(
                        trf!(
                            "{n} Häuser exportiert nach {}",
                            "{n} houses exported to {}",
                            ziel.display()
                        ),
                        false,
                    )
                }
                Err(e) => app.melden(
                    trf!("Export nicht möglich: {e}", "Export not possible: {e}"),
                    true,
                ),
            }
            Task::none()
        }
        // abgebrochene Dialoge
        _ => Task::none(),
    }
}

fn dialog_neu() -> Task<Message> {
    Task::perform(
        async {
            rfd::AsyncFileDialog::new()
                .set_title(tr!("Neues Projekt anlegen", "Create new project"))
                .set_file_name("Ort.hausgeschichte")
                .add_filter("Hausgeschichte", &[ENDUNG])
                .save_file()
                .await
                .map(|h| h.path().to_path_buf())
        },
        Message::NeuesProjektGewaehlt,
    )
}

fn dialog_tabelle() -> Task<Message> {
    Task::perform(
        async {
            rfd::AsyncFileDialog::new()
                .set_title(tr!("Tabelle importieren", "Import table"))
                .add_filter(
                    tr!("Tabellen", "Tables"),
                    &["ods", "xlsx", "xls", "csv", "tsv", "txt"],
                )
                .pick_files()
                .await
                .map(|liste| liste.iter().map(|h| h.path().to_path_buf()).collect())
        },
        Message::TabelleGewaehlt,
    )
}

pub(crate) fn gleiche_datei(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

fn beispiel_meldung(k: &beispiel::Kopie) -> String {
    let ort = k.pfad.display();
    if k.neu {
        trf!(
            "Das ist deine eigene Kopie des Beispiels. Du kannst darin alles ausprobieren und ändern. Alle Namen und Häuser sind erfunden. Gespeichert unter {ort}",
            "This is your own copy of the example. You can try out and change everything in it. All names and houses are invented. Saved as {ort}"
        )
    } else {
        trf!(
            "Das ist deine Kopie des Beispiels von vorher, mit allen Änderungen. Für ein frisches Beispiel lösche diese Datei oder benenne sie um: {ort}",
            "This is your earlier copy of the example, with all changes. For a fresh example, delete or rename this file: {ort}"
        )
    }
}

/// Öffnet die Datei oder wechselt zu ihrem Tab; `false`, wenn es nicht ging (ist gemeldet).
fn oeffnen(app: &mut App, pfad: &Path) -> bool {
    let offen = app
        .tabs
        .iter()
        .position(|t| matches!(t, Tab::Projekt(p) if gleiche_datei(&p.pfad, pfad)));
    if let Some(i) = offen {
        app.letztes_projekt = Some(i);
        app.aktiv = i;
        app.datei_offen = false;
        return true;
    }
    match ProjektTab::oeffnen(pfad) {
        Ok(tab) => {
            let umgestellt = tab.projekt.umstellung_meldung();
            tab_hinzufuegen(app, tab);
            if let Some(text) = umgestellt {
                app.melden(text, false);
            }
            true
        }
        Err(e) => {
            app.melden(e.to_string(), true);
            false
        }
    }
}

fn tab_hinzufuegen(app: &mut App, tab: ProjektTab) {
    if let Some(datei) = app.zuletzt_datei.clone() {
        app.zuletzt = zuletzt::merken(&datei, &tab.pfad);
    }
    app.datei_offen = false;
    app.tabs.push(Tab::Projekt(Box::new(tab)));
    app.aktiv = app.tabs.len() - 1;
    app.letztes_projekt = Some(app.aktiv);
}
