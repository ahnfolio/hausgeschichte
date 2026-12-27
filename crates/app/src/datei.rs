//! Datei-Aktionen: neues Projekt, öffnen, Vorlage importieren, für die Website exportieren.
//!
//! Die Dialoge laufen als `Task` über `rfd`; ihr Ergebnis kommt als `…Gewaehlt`-Nachricht
//! zurück. So lässt sich alles Weitere ohne Dialog testen.

use std::path::{Path, PathBuf};

use iced::Task;

use crate::app::{App, Message, ProjektTab, Tab};
use crate::zuletzt;

const ENDUNG: &str = "hausgeschichte";

fn mit_endung(pfad: PathBuf, endung: &str) -> PathBuf {
    if pfad.extension().is_some_and(|e| e == endung) {
        pfad
    } else {
        pfad.with_extension(endung)
    }
}

fn tausender(n: u64) -> String {
    let s = n.to_string();
    let mut aus = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            aus.push('.');
        }
        aus.push(c);
    }
    aus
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
                            "Projekt angelegt. Wähle jetzt die Tabelle (.ods, .xlsx oder .csv), oder alle Brandkataster-Abschriften auf einmal.",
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
                    .set_title("Projektdatei öffnen")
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
        Message::TabelleImportieren => dialog_tabelle(),
        Message::TabelleGewaehlt(Some(dateien)) => {
            app.datei_offen = false;
            if import_tabelle::brandkataster(&dateien) {
                return update(app, Message::VorlageGewaehlt(Some(dateien)));
            }
            if dateien.len() != 1 {
                app.melden(
                    "Bitte eine Tabelle wählen. Mehrere Dateien auf einmal gehen nur bei den Brandkataster-Abschriften.",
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
            let ergebnis = p.aendern("Brandkataster importieren", |pr| {
                import_brandkataster::import::importieren(pr, &dateien)
            });
            match ergebnis {
                Ok(z) => {
                    app.datei_offen = false;
                    let Some(p) = app.projekt_mut() else {
                        return Task::none();
                    };
                    let fundstellen: u64 = z.fundstellen_je_quelle.iter().map(|q| q.1).sum();
                    let pruefen: u64 = z.fundstellen_je_quelle.iter().map(|q| q.2).sum();
                    let text = format!(
                        "Brandkataster erkannt und importiert: {} Fundstellen aus {} Quellen, {} Häuser, {} Personen. {} Fundstellen sind zu prüfen.",
                        tausender(fundstellen),
                        z.fundstellen_je_quelle.len(),
                        tausender(z.haeuser),
                        tausender(z.personen),
                        tausender(pruefen)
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
                        .set_title("Für die Website exportieren")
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
                        format!("{n} Häuser exportiert nach {}", ziel.display()),
                        false,
                    )
                }
                Err(e) => app.melden(format!("Export nicht möglich: {e}"), true),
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
                .set_title("Neues Projekt anlegen")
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
                .set_title("Tabelle importieren")
                .add_filter("Tabellen", &["ods", "xlsx", "xls", "csv", "tsv", "txt"])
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

fn oeffnen(app: &mut App, pfad: &Path) {
    let offen = app
        .tabs
        .iter()
        .position(|t| matches!(t, Tab::Projekt(p) if gleiche_datei(&p.pfad, pfad)));
    if let Some(i) = offen {
        app.letztes_projekt = Some(i);
        app.aktiv = i;
        app.datei_offen = false;
        return;
    }
    match ProjektTab::oeffnen(pfad) {
        Ok(tab) => {
            let umgestellt = tab.projekt.umstellung_meldung();
            tab_hinzufuegen(app, tab);
            if let Some(text) = umgestellt {
                app.melden(text, false);
            }
        }
        Err(e) => app.melden(e.to_string(), true),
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
