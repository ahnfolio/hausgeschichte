//! Automatische Aktualisierung, nach dem Vorbild von Lesepult: beim Start höchstens einmal am
//! Tag nachsehen, ob es im öffentlichen Repository eine neuere Fassung gibt ([`quelle`]), sie
//! auf Klick laden, einbauen und neu starten ([`einbau`]).
//!
//! Von selbst erscheint nur der Knopf in der obersten Leiste. Hausgeschichte speichert jede
//! Änderung sofort; nur eine offene Eingabemaske hält den Neustart auf ([`App::offene_eingabe`]).

pub mod einbau;
pub mod einstellungen;
mod netz;
pub mod quelle;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use iced::futures::channel::mpsc;
use iced::widget::{Space, button, column, container, opaque, progress_bar, row};
use iced::{Alignment, Color, Element, Length, Task};

use crate::app::{App, Message, Tab};
use crate::task::blockierend;
use crate::ui::{halbfett, pfad, symbol, t};
use crate::{stil, zuletzt};
use einbau::{Einbau, Ort};
use einstellungen::{Einstellungen, Fassung};

/// Die laufende Fassung.
pub const EIGENE: &str = env!("CARGO_PKG_VERSION");

const FEHLT_FUER_SYSTEM: sprache::Wort = sprache::Wort::neu(
    "Für diesen Rechner gibt es keine fertige Fassung zum Laden.",
    "There is no ready-made version to download for this computer.",
);

#[derive(Debug, Clone)]
pub enum AktualisierungNachricht {
    /// Hilfe › „Nach neuer Fassung suchen“.
    Suchen,
    /// Antwort; `wunsch`: Der Nutzer hat danach gefragt.
    Gefunden {
        wunsch: bool,
        ergebnis: Result<Option<Fassung>, String>,
    },
    /// Knopf in der obersten Leiste.
    Zeigen,
    /// Den Dialog schließen, sonst nichts.
    Zu,
    Spaeter,
    /// „Jetzt aktualisieren“, „Noch einmal versuchen“, „Jetzt neu starten“.
    Jetzt,
    /// Geladene Bytes.
    Fortschritt(u64),
    Abbrechen,
    Bereit(Result<Einbau, String>),
    /// Seite des Releases im Browser.
    Seite,
    SeiteOffen(Result<(), String>),
    /// Einstellungen › „Nach neuen Fassungen suchen“.
    BeimStartUmschalten,
    /// Beim Start: Vorher sollte diese Fassung eingebaut werden.
    Neugestartet(Option<String>),
}

impl AktualisierungNachricht {
    /// Kommt aus dem Hintergrund, nicht vom Nutzer.
    pub(crate) fn hintergrund(&self) -> bool {
        use AktualisierungNachricht as N;
        matches!(
            self,
            N::Gefunden { .. }
                | N::Fortschritt(_)
                | N::Bereit(_)
                | N::SeiteOffen(_)
                | N::Neugestartet(_)
        )
    }
}

#[derive(Debug, Clone, Default)]
pub enum Phase {
    #[default]
    Ruhe,
    Laedt {
        bytes: u64,
        abbrechen: Arc<AtomicBool>,
    },
    Fehler(String),
    /// Hier geht es grundsätzlich nicht (etwa aus dem Abbild gestartet).
    Unmoeglich(String),
    /// Geladen und geprüft; es fehlt nur der Neustart.
    Bereit(Einbau),
}

#[derive(Debug, Default)]
pub struct Zustand {
    pub phase: Phase,
    /// Ist der Dialog offen?
    pub dialog: bool,
    pub einstellungen: Einstellungen,
    /// `None`: nichts merken (kein Einstellungsordner).
    datei: Option<PathBuf>,
    /// Die Datei ist da, aber unlesbar: nichts überschreiben und nicht von selbst suchen.
    pub kaputt: Option<String>,
    /// Downloads und Merkzettel.
    ablage: PathBuf,
    /// Prüft vor dem Dialog, ob es hier geht; nur in der echten App gesetzt.
    pub ort: Option<fn() -> Result<Ort, String>>,
    /// Fester Tag für Tests.
    pub heute: Option<String>,
}

impl Zustand {
    pub(crate) fn laden(zuletzt_datei: Option<&Path>) -> Self {
        let datei = zuletzt_datei.map(|d| d.with_file_name("einstellungen.json"));
        let (einstellungen, kaputt) = match datei.as_deref().map(einstellungen::laden) {
            None => Default::default(),
            Some(Ok(e)) => (e, None),
            Some(Err(grund)) => (Einstellungen::default(), Some(grund)),
        };
        Zustand {
            einstellungen,
            kaputt,
            ablage: datei
                .as_deref()
                .map_or_else(std::env::temp_dir, Path::to_path_buf)
                .with_file_name("aktualisierung"),
            datei,
            ..Default::default()
        }
    }

    fn heute(&self) -> String {
        self.heute
            .clone()
            .unwrap_or_else(|| kern::export::jetzt()[..10].to_owned())
    }

    fn neue_fassung(&self) -> Option<&Fassung> {
        let f = self.einstellungen.aktualisierung.gefunden.as_ref()?;
        (quelle::neuer(&f.version, EIGENE) && quelle::gueltig(f)).then_some(f)
    }

    fn laeuft(&self) -> bool {
        matches!(self.phase, Phase::Laedt { .. } | Phase::Bereit(_))
    }

    /// Die neuere Fassung, die die oberste Leiste anbietet.
    pub fn angebot(&self) -> Option<&Fassung> {
        let spaeter = self.einstellungen.aktualisierung.spaeter.as_deref();
        self.neue_fassung()
            .filter(|_| self.laeuft() || spaeter != Some(&self.heute()))
    }

    /// Ist beim Start nachzusehen?
    pub fn faellig(&self) -> bool {
        let a = &self.einstellungen.aktualisierung;
        a.suchen
            && self.kaputt.is_none()
            && quelle::DATEI.is_some()
            && a.gesucht.as_deref() != Some(&self.heute())
    }

    pub fn sucht_beim_start(&self) -> bool {
        self.einstellungen.aktualisierung.suchen && self.kaputt.is_none()
    }

    /// Bricht einen Download ab und wartet kurz auf ihn: Er soll das Programm nicht überleben.
    /// Der Faden hält die zweite Kopie von `abbrechen` und sieht alle 250 ms danach.
    fn aufhoeren(&mut self) {
        match &self.phase {
            Phase::Laedt { abbrechen, .. } => {
                abbrechen.store(true, Ordering::Relaxed);
                for _ in 0..20 {
                    if Arc::strong_count(abbrechen) == 1 {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
            Phase::Bereit(e) => e.verwerfen(),
            _ => {}
        }
        self.phase = Phase::Ruhe;
    }
}

fn nachricht(n: AktualisierungNachricht) -> Message {
    Message::Aktualisierung(n)
}

fn suchen(wunsch: bool, datei: &'static str) -> Task<Message> {
    Task::perform(
        blockierend(move || {
            let antwort = netz::text(quelle::ADRESSE).map_err(|e| e.to_string())?;
            quelle::aus_antwort(&antwort, datei)
        }),
        move |ergebnis| nachricht(AktualisierungNachricht::Gefunden { wunsch, ergebnis }),
    )
}

/// Öffnet eine Internetseite im Browser oder einen Ordner.
pub(crate) fn seite_oeffnen(seite: &str) -> Result<(), String> {
    let programm = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let status = std::process::Command::new(programm)
        .arg(seite)
        .status()
        .map_err(|e| e.to_string())?;
    // Der Explorer meldet auch bei Erfolg einen Fehlercode.
    if status.success() || cfg!(windows) {
        Ok(())
    } else {
        Err(trf!(
            "{programm} endete mit {status}",
            "{programm} ended with {status}"
        ))
    }
}

impl crate::app::ProjektTab {
    /// Eine Eingabemaske dieses Projekts, deren Inhalt verloren ginge.
    pub fn offene_eingabe(&self) -> Option<&'static str> {
        [
            (
                self.erfassung.is_some(),
                tr!("eine Fundstelle", "a source entry"),
            ),
            (
                self.quelle_entwurf.is_some(),
                tr!("die Angaben einer Quelle", "the details of a source"),
            ),
            (
                self.tabellen_import.is_some(),
                tr!("ein Tabellen-Import", "a table import"),
            ),
            (
                self.karten_import.is_some(),
                tr!("ein Karten-Import", "a map import"),
            ),
            (
                !self.namen_entwurf.is_empty(),
                tr!(
                    "ein geänderter Name unter „Prüfen“",
                    "a changed name under “Review”"
                ),
            ),
            (
                self.regel_entwurf != Default::default(),
                tr!("eine Zuordnungsregel", "an assignment rule"),
            ),
            (
                !self.zaehlung_name.trim().is_empty(),
                tr!(
                    "der Name einer neuen Zählung",
                    "the name of a new numbering"
                ),
            ),
        ]
        .into_iter()
        .find_map(|(offen, was)| offen.then_some(was))
    }
}

impl App {
    /// Nur in der echten App, nie in einem Test: Hinweis nach einem Neustart und die Suche.
    pub(crate) fn aktualisierung_beim_start(&mut self) -> Task<Message> {
        let a = &mut self.aktualisierung;
        a.ort = Some(einbau::ort);
        if let Some(d) = dirs::data_local_dir() {
            a.ablage = d.join(zuletzt::ORDNER).join("aktualisierung");
        }
        let ablage = a.ablage.clone();
        let vorher = Task::perform(
            blockierend(move || Ok(einbau::nach_neustart(&ablage))),
            |r| nachricht(AktualisierungNachricht::Neugestartet(r.ok().flatten())),
        );
        let suche = match quelle::DATEI {
            Some(datei) if a.faellig() => suchen(false, datei),
            _ => Task::none(),
        };
        Task::batch([vorher, suche])
    }

    /// Das Fenster soll zu: einen Download nicht weiterlaufen lassen, dann enden.
    pub(crate) fn beenden(&mut self) -> Task<Message> {
        self.aktualisierung.aufhoeren();
        iced::exit()
    }

    /// Eine Eingabemaske, deren Inhalt beim Beenden verloren ginge: (was, Projekt).
    pub fn offene_eingabe(&self) -> Option<(&'static str, &str)> {
        self.tabs.iter().find_map(|tab| {
            let Tab::Projekt(p) = tab else { return None };
            Some((p.offene_eingabe()?, p.name.as_str()))
        })
    }

    pub(crate) fn einstellungen_speichern(&mut self) {
        let a = &self.aktualisierung;
        if a.kaputt.is_none()
            && let Some(datei) = &a.datei
        {
            // Beim nächsten Start wird dann eben noch einmal nachgesehen.
            let _ = einstellungen::speichern(datei, &a.einstellungen);
        }
    }

    /// Einbauen und neu starten, außer eine Eingabe ist noch offen.
    fn neu_starten(&mut self, e: Einbau) -> Task<Message> {
        if self.offene_eingabe().is_some() {
            self.aktualisierung.phase = Phase::Bereit(e);
            self.aktualisierung.dialog = true;
            return Task::none();
        }
        match e.ausfuehren() {
            Ok(()) => {
                self.aktualisierung.phase = Phase::Ruhe;
                self.aktualisierung.dialog = false;
                iced::exit()
            }
            Err(grund) => {
                e.verwerfen();
                self.aktualisierung.phase = Phase::Fehler(grund);
                self.aktualisierung.dialog = true;
                Task::none()
            }
        }
    }

    fn aktualisierungsdialog_zeigen(&mut self) {
        let a = &mut self.aktualisierung;
        if matches!(a.phase, Phase::Ruhe | Phase::Unmoeglich(_)) {
            a.phase = match a.ort.map(|ort| ort()) {
                Some(Err(grund)) => Phase::Unmoeglich(grund),
                _ => Phase::Ruhe,
            };
        }
        a.dialog = true;
    }

    /// Meldung mit dem Knopf „Zur Download-Seite“.
    fn melden_mit_seite(&mut self, text: impl Into<String>, fehler: bool) {
        self.melden(text, fehler);
        if let Some(m) = &mut self.meldung {
            m.download_seite = true;
        }
    }

    pub(crate) fn aktualisierung_nachricht(&mut self, n: AktualisierungNachricht) -> Task<Message> {
        use AktualisierungNachricht as N;
        match n {
            N::Suchen => match quelle::DATEI {
                Some(datei) => {
                    self.melden(
                        tr!(
                            "Suche nach einer neuen Fassung …",
                            "Looking for a new version …"
                        ),
                        false,
                    );
                    return suchen(true, datei);
                }
                None => self.melden_mit_seite(FEHLT_FUER_SYSTEM, false),
            },
            N::Gefunden {
                wunsch,
                ergebnis: Ok(f),
            } => {
                let heute = self.aktualisierung.heute();
                let laeuft = self.aktualisierung.laeuft();
                let a = &mut self.aktualisierung.einstellungen.aktualisierung;
                a.gesucht = Some(heute);
                if !laeuft {
                    a.gefunden = f.filter(|f| quelle::neuer(&f.version, EIGENE));
                }
                if wunsch {
                    a.spaeter = None;
                    if self.aktualisierung.neue_fassung().is_some() {
                        self.meldung = None;
                        self.aktualisierungsdialog_zeigen();
                    } else {
                        self.melden(
                            trf!(
                                "Hausgeschichte ist aktuell ({EIGENE}).",
                                "Hausgeschichte is up to date ({EIGENE})."
                            ),
                            false,
                        );
                    }
                }
                self.einstellungen_speichern();
            }
            // Beim Start still: Beim nächsten Start geht es wieder.
            N::Gefunden { wunsch: false, .. } => {}
            N::Gefunden {
                ergebnis: Err(e), ..
            } => self.melden_mit_seite(
                trf!(
                    "Ob es eine neue Fassung gibt, lässt sich gerade nicht feststellen ({e}).",
                    "Cannot tell right now whether there is a new version ({e})."
                ),
                true,
            ),
            N::Zeigen => self.aktualisierungsdialog_zeigen(),
            N::Zu => self.aktualisierung.dialog = false,
            N::Spaeter => {
                let a = &mut self.aktualisierung;
                a.dialog = false;
                a.einstellungen.aktualisierung.spaeter = Some(a.heute());
                // Die Kopie neben der alten Fassung verschwindet; die geladene Datei bleibt.
                if let Phase::Bereit(e) = std::mem::take(&mut a.phase) {
                    e.verwerfen();
                }
                self.einstellungen_speichern();
            }
            N::Jetzt => return self.aktualisieren(),
            N::Fortschritt(b) => {
                if let Phase::Laedt { bytes, .. } = &mut self.aktualisierung.phase {
                    *bytes = b;
                }
            }
            N::Abbrechen => {
                if let Phase::Laedt { abbrechen, .. } = &self.aktualisierung.phase {
                    abbrechen.store(true, Ordering::Relaxed);
                }
                self.aktualisierung.dialog = false;
            }
            N::Bereit(ergebnis) => {
                let abgebrochen = match &self.aktualisierung.phase {
                    Phase::Laedt { abbrechen, .. } => abbrechen.load(Ordering::Relaxed),
                    _ => true,
                };
                match ergebnis {
                    _ if abgebrochen => {
                        self.aktualisierung.phase = Phase::Ruhe;
                        if let Ok(e) = ergebnis {
                            e.verwerfen();
                        }
                    }
                    // Ist der Dialog zu, arbeitet der Nutzer weiter: nicht ungefragt schließen.
                    Ok(e) if self.aktualisierung.dialog => return self.neu_starten(e),
                    Ok(e) => self.aktualisierung.phase = Phase::Bereit(e),
                    Err(e) => self.aktualisierung.phase = Phase::Fehler(e),
                }
            }
            N::Seite => {
                let seite = self
                    .aktualisierung
                    .neue_fassung()
                    .map_or(quelle::SEITE.to_owned(), |f| f.seite.clone());
                return Task::perform(blockierend(move || seite_oeffnen(&seite)), |r| {
                    nachricht(N::SeiteOffen(r))
                });
            }
            N::SeiteOffen(Ok(())) => {}
            N::SeiteOffen(Err(e)) => self.melden(
                trf!(
                    "Der Browser öffnet sich nicht ({e}). Die Seite: {}",
                    "The browser does not open ({e}). The page: {}",
                    quelle::SEITE
                ),
                true,
            ),
            N::BeimStartUmschalten => {
                if let Some(grund) = &self.aktualisierung.kaputt {
                    let text = trf!(
                        "Die Einstellungen (einstellungen.json) sind nicht lesbar, deshalb sucht Hausgeschichte nicht von selbst ({grund}).",
                        "The settings (einstellungen.json) cannot be read, so Hausgeschichte does not check by itself ({grund})."
                    );
                    self.melden(text, true);
                    return Task::none();
                }
                let a = &mut self.aktualisierung.einstellungen.aktualisierung;
                a.suchen = !a.suchen;
                let text = if a.suchen {
                    tr!(
                        "Hausgeschichte sieht beim Start nach neuen Fassungen, höchstens einmal am Tag.",
                        "Hausgeschichte looks for new versions at startup, at most once a day."
                    )
                } else {
                    tr!(
                        "Hausgeschichte sieht nicht mehr von selbst nach neuen Fassungen.",
                        "Hausgeschichte no longer looks for new versions by itself."
                    )
                };
                self.melden(text, false);
                self.einstellungen_speichern();
            }
            N::Neugestartet(None) => {}
            N::Neugestartet(Some(v)) if v == EIGENE => {
                self.melden(
                    trf!(
                        "Hausgeschichte ist jetzt auf dem neuesten Stand ({v}).",
                        "Hausgeschichte is now up to date ({v})."
                    ),
                    false,
                );
            }
            N::Neugestartet(Some(v)) => self.melden_mit_seite(
                trf!(
                    "Die Aktualisierung auf {v} hat nicht geklappt. Es läuft weiter {EIGENE}.",
                    "The update to {v} did not work. {EIGENE} keeps running."
                ),
                true,
            ),
        }
        Task::none()
    }

    fn aktualisieren(&mut self) -> Task<Message> {
        match &self.aktualisierung.phase {
            Phase::Laedt { .. } | Phase::Unmoeglich(_) => return Task::none(),
            Phase::Bereit(e) => {
                let e = e.clone();
                return self.neu_starten(e);
            }
            Phase::Ruhe | Phase::Fehler(_) => {}
        }
        let Some(f) = self.aktualisierung.neue_fassung().cloned() else {
            return Task::none();
        };
        let abbrechen = Arc::new(AtomicBool::new(false));
        self.aktualisierung.phase = Phase::Laedt {
            bytes: 0,
            abbrechen: abbrechen.clone(),
        };
        let ablage = self.aktualisierung.ablage.clone();
        let (sender, strom) = mpsc::unbounded();
        Task::batch([
            Task::run(strom, |b| {
                nachricht(AktualisierungNachricht::Fortschritt(b))
            }),
            Task::perform(
                blockierend(move || {
                    let ort = einbau::ort()?;
                    einbau::vorbereiten(&ort, &f, &ablage, &abbrechen, &mut |b| {
                        let _ = sender.unbounded_send(b);
                    })
                }),
                |r| nachricht(AktualisierungNachricht::Bereit(r)),
            ),
        ])
    }
}

fn mb(bytes: u64) -> u64 {
    bytes.div_ceil(1_000_000)
}

/// Der Dialog nach dem Klick auf „Neue Fassung“, über der ganzen Oberfläche.
pub fn dialog(app: &App) -> Element<'_, Message> {
    use AktualisierungNachricht as N;
    let knopf = |wort: &'static str, n: N, haupt: bool| -> Element<'_, Message> {
        button(t(wort))
            .padding([7, 14])
            .style(if haupt {
                stil::knopf_primaer
            } else {
                stil::knopf
            })
            .on_press(nachricht(n))
            .into()
    };
    let a = &app.aktualisierung;
    let f = a.einstellungen.aktualisierung.gefunden.as_ref();
    let version = f.map_or("", |f| f.version.as_str());
    let groesse = f.map_or(1, |f| f.groesse.max(1));
    let kopf = column![
        row![
            halbfett(
                trf!(
                    "Hausgeschichte {version} ist da",
                    "Hausgeschichte {version} is here"
                ),
                18
            )
            .width(Length::Fill),
            button(symbol(pfad::KREUZ, 16.0, stil::TEXT2))
                .padding(4)
                .style(stil::flach)
                .on_press(nachricht(N::Zu)),
        ]
        .align_y(Alignment::Center),
        t(trf!("Du hast {EIGENE}.", "You have {EIGENE}.")),
    ]
    .spacing(10);
    let (inhalt, knoepfe) = match &a.phase {
        Phase::Ruhe => (
            kopf.push(t(trf!(
                "Hausgeschichte schließt sich kurz und startet neu; deine Projekte sind gespeichert. Dafür werden {} MB geladen.", "Hausgeschichte closes briefly and restarts; your projects are saved. {} MB will be downloaded for this.",
                mb(groesse)
            ))),
            vec![
                knopf(tr!("Was ist neu?", "What’s new?"), N::Seite, false),
                knopf(tr!("Später", "Later"), N::Spaeter, false),
                knopf(tr!("Jetzt aktualisieren", "Update now"), N::Jetzt, true),
            ],
        ),
        Phase::Unmoeglich(grund) => (
            kopf.push(t(grund.as_str())).push(t(
                tr!("Du kannst die neue Fassung selbst von der Download-Seite laden.", "You can download the new version yourself from the download page."),
            )),
            vec![
                knopf(tr!("Später", "Later"), N::Spaeter, false),
                knopf(tr!("Zur Download-Seite", "To the download page"), N::Seite, true),
            ],
        ),
        Phase::Laedt { bytes, .. } => (
            kopf.push(t(if *bytes >= groesse {
                tr!("Geladen, wird geprüft …", "Downloaded, checking …").to_owned()
            } else {
                trf!("{} von {} MB geladen", "{} of {} MB downloaded", bytes / 1_000_000, mb(groesse))
            }))
            .push(progress_bar(0.0..=groesse as f32, *bytes as f32).girth(6))
            .push(t(tr!("Danach startet Hausgeschichte neu.", "Hausgeschichte restarts afterwards."))),
            vec![knopf(tr!("Abbrechen", "Cancel"), N::Abbrechen, false)],
        ),
        Phase::Fehler(grund) => (
            kopf.push(t(trf!("Das hat nicht geklappt: {grund}", "That did not work: {grund}")))
                .push(t(
                    tr!("Deine Fassung ist unverändert. Du kannst die neue auch selbst von der Download-Seite laden.", "Your version is unchanged. You can also download the new one yourself from the download page."),
                )),
            vec![
                knopf(tr!("Später", "Later"), N::Spaeter, false),
                knopf(tr!("Noch einmal versuchen", "Try again"), N::Jetzt, false),
                knopf(tr!("Zur Download-Seite", "To the download page"), N::Seite, true),
            ],
        ),
        Phase::Bereit(_) => match app.offene_eingabe() {
            Some((was, projekt)) => (
                kopf.push(t(trf!(
                    "Die neue Fassung ist geladen. Im Projekt „{projekt}“ ist noch etwas offen und nicht gespeichert: {was}.", "The new version has been downloaded. In the project “{projekt}” something is still open and not saved: {was}."
                )))
                .push(t(
                    tr!("Speichere die Eingabe oder brich sie ab. Danach geht es oben rechts mit „Neue Fassung“ weiter.", "Save your input or cancel it. Then continue at the top right with “New version”."),
                )),
                vec![
                    knopf(tr!("Später", "Later"), N::Spaeter, false),
                    knopf(tr!("Zurück zur Eingabe", "Back to the input"), N::Zu, true),
                ],
            ),
            None => (
                kopf.push(t(
                    tr!("Die neue Fassung ist geladen. Hausgeschichte schließt sich kurz und startet neu.", "The new version has been downloaded. Hausgeschichte closes briefly and restarts."),
                )),
                vec![
                    knopf(tr!("Später", "Later"), N::Spaeter, false),
                    knopf(tr!("Jetzt neu starten", "Restart now"), N::Jetzt, true),
                ],
            ),
        },
    };
    let mut fuss = row![Space::new().width(Length::Fill)].spacing(8);
    for k in knoepfe {
        fuss = fuss.push(k);
    }
    let fenster = container(column![inhalt, fuss].spacing(20))
        .style(stil::menue)
        .padding(20)
        .width(500);
    opaque(
        container(fenster)
            .center(Length::Fill)
            .style(|_| container::background(Color::from_rgba(0.0, 0.0, 0.0, 0.35))),
    )
}
