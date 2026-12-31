//! Übergaben aus dem Lesepult: von Hand einlesen mit Vorschau, spätere Änderungen von selbst
//! übernehmen, Fragen beantworten („Prüfen › Aus Lesepult“), und was davon im Haus steht.
//!
//! Gelesen und geprüft wird neben der Oberfläche, geschrieben in einem Schritt, damit
//! „Rückgängig“ greift. Jedes offene Projekt sieht nur nach seinen eigenen Dateien.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use iced::widget::{Space, button, checkbox, column, container, pick_list, row, scrollable, text};
use iced::{Alignment, Element, Length, Task};
use kern::lesepult::{
    Antwort, Bericht, Entfernt, Frage, Lage, Lesefehler, LesepultProjekt, Rueckgabe, Uebergabe,
    Vorschau, Zuordnung, lesen, uebergabedateien,
};
use kern::{FundstelleDetail, HausAnsicht, NennungDetail};

use crate::anordnung::Teil;
use crate::anzeige;
use crate::app::{App, Message, ProjektTab, PruefArt, Tab, Workspace};
use crate::stil;
use crate::ui::{self, halbfett, klein, t};

/// Eine unvollständige Datei wird nach dieser Zeit noch einmal gelesen …
pub const WARTEN: Duration = Duration::from_secs(30);
/// … und nach so vielen Versuchen gemeldet.
const VERSUCHE: u8 = 3;

/// Was von einer Übergabedatei bekannt ist.
#[derive(Debug)]
pub struct Datei {
    groesse: u64,
    zeit: Option<SystemTime>,
    versuche: u8,
    pub zustand: Dateizustand,
}

#[derive(Debug)]
pub enum Dateizustand {
    /// Wird gerade gelesen.
    Lesend,
    Da(Arc<Uebergabe>),
    /// Unvollständig: ab dann noch einmal.
    Warten(Instant),
    /// Gemeldet; erst eine neue Fassung wird wieder gelesen.
    Aufgegeben(String),
}

/// Eine Übergabe, die auf den Menschen wartet.
#[derive(Debug, Clone)]
pub struct Angebot {
    pub uebergabe: Arc<Uebergabe>,
    pub lage: Lage,
}

/// Die offene Vorschau vor dem ersten Einlesen.
#[derive(Debug)]
pub struct Einlesen {
    uebergabe: Arc<Uebergabe>,
    pub vorschau: Vorschau,
    pub zuordnung: Zuordnung,
    /// Die Datei nennt kein Ziel: Dass sie zu diesem Dorf gehört, muss der Mensch wissen.
    ohne_ziel: bool,
}

#[derive(Debug, Default)]
pub struct Zustand {
    pub projekte: Vec<LesepultProjekt>,
    pub fragen: Vec<Frage>,
    pub dateien: BTreeMap<PathBuf, Datei>,
    pub angebote: Vec<Angebot>,
    pub vorschau: Option<Einlesen>,
    /// Rückfrage vor dem Entfernen (Kennung des Lesepult-Projekts).
    pub entfernen: Option<(String, Entfernt)>,
    /// Was die Rückgabe einer umgezogenen Quelle ändern würde.
    pub rueckgabe: Option<(Arc<Uebergabe>, Rueckgabe)>,
    /// Prüfsummen, zu denen schon eine Meldung kam oder deren Übernahme scheiterte.
    gemeldet: BTreeSet<String>,
    gescheitert: BTreeSet<String>,
}

impl Zustand {
    /// Was unter „Aus Lesepult“ auf den Menschen wartet.
    pub fn offen(&self) -> usize {
        self.fragen.len() + self.angebote.len()
    }
}

#[derive(Debug, Clone)]
pub enum Nachricht {
    /// Datei wählen.
    Waehlen,
    Gewaehlt(Option<PathBuf>),
    Gelesen {
        projekt: PathBuf,
        datei: PathBuf,
        von_hand: bool,
        ergebnis: Result<Arc<Uebergabe>, Lesefehler>,
    },
    /// Vorschau einer bereitliegenden Übergabe öffnen.
    Ansehen(String),
    Quelle(String, Option<i64>),
    Zaehlung(String, Option<i64>),
    Automatisch(bool),
    Einlesen,
    Abbrechen,
    /// Eine bereitliegende Übergabe übernehmen oder auf sich beruhen lassen.
    Uebernehmen(String),
    Uebergehen(String),
    /// Automatische Übernahme eines Lesepult-Projekts.
    Schalter(String, bool),
    Antworten(i64, Antwort),
    EntfernenFragen(Option<String>),
    Entfernen(String),
    /// Eine Quelle von hier ins Lesepult geben: Ziel wählen, dann schreiben.
    Umziehen(i64),
    UmziehenNach(i64, Option<PathBuf>),
    /// Die angesehene Rückgabe übernehmen oder schließen.
    Zuruecknehmen,
    RueckgabeSchliessen,
}

impl Nachricht {
    /// Kommt von selbst, nicht durch einen Klick.
    pub fn hintergrund(&self) -> bool {
        matches!(
            self,
            Nachricht::Gelesen {
                von_hand: false,
                ..
            }
        )
    }
}

fn anzahl(n: usize, eins: &str, viele: &str) -> String {
    format!("{n} {}", if n == 1 { eins } else { viele })
}

impl ProjektTab {
    /// Lesepult-Projekte, Fragen und bereitliegende Übergaben neu lesen.
    pub fn lesepult_laden(&mut self) -> kern::Result<()> {
        self.lesepult.projekte = self.projekt.lesepult_projekte()?;
        self.lesepult.fragen = self.projekt.lesepult_fragen()?;
        // Die offene Vorschau folgt jeder Änderung, auch von einem anderen Programm.
        if let Some((u, _)) = self.lesepult.rueckgabe.take()
            && self.projekt.lesepult_lage(&u)? == Lage::Rueckgabe
        {
            let r = self.projekt.ausleihe_vorschau(&u)?;
            self.lesepult.rueckgabe = Some((u, r));
        }
        self.lesepult_angebote()
    }

    fn lesepult_angebote(&mut self) -> kern::Result<()> {
        let mut angebote = Vec::new();
        for d in self.lesepult.dateien.values() {
            let Dateizustand::Da(u) = &d.zustand else {
                continue;
            };
            let lage = self.projekt.lesepult_lage(u)?;
            let wartet = match lage {
                Lage::Neu { .. } | Lage::NichtNeuer | Lage::Rueckgabe => true,
                Lage::Uebernehmen { automatisch } => {
                    !automatisch || self.lesepult.gescheitert.contains(&u.pruefsumme)
                }
                Lage::AnderesZiel | Lage::Unveraendert | Lage::FremdeAusleihe => false,
            };
            if wartet {
                angebote.push(Angebot {
                    uebergabe: u.clone(),
                    lage,
                });
            }
        }
        self.lesepult.angebote = angebote;
        Ok(())
    }

    /// Schaltet die automatische Übernahme ab, wo „Rückgängig“ eine Übernahme zurückgenommen
    /// hat (`vorher`: Stand davor). `true`, wenn das irgendwo so war.
    pub(crate) fn lesepult_anhalten(&mut self, vorher: &[LesepultProjekt]) -> kern::Result<bool> {
        let mut angehalten = false;
        for v in vorher {
            let jetzt = self
                .lesepult
                .projekte
                .iter()
                .find(|x| x.herkunft == v.herkunft);
            let zurueck = jetzt.is_none_or(|j| j.pruefsumme != v.pruefsumme);
            if zurueck && v.automatisch {
                angehalten = true;
                self.projekt.lesepult_automatisch(&v.herkunft, false)?;
            }
        }
        if angehalten {
            self.lesepult_laden()?;
        }
        Ok(angehalten)
    }

    /// Sichert die Projektdatei und übernimmt die Übergabe als einen Schritt.
    fn lesepult_uebernehmen(
        &mut self,
        u: &Uebergabe,
        zuordnung: Option<&Zuordnung>,
    ) -> Result<Bericht, String> {
        self.projekt.lesepult_sichern(u.herkunft()).map_err(|e| {
            trf!(
                "Keine Sicherung möglich, deshalb nichts übernommen: {e}",
                "No backup possible, so nothing was taken over: {e}"
            )
        })?;
        let bericht = self.aendern(
            &trf!(
                "Aus Lesepult übernehmen ({})",
                "Take over from Lesepult ({})",
                u.titel()
            ),
            |pr| pr.lesepult_uebernehmen(u, zuordnung),
        )?;
        self.neu_laden_mit_stellen()?;
        Ok(bericht)
    }

    /// Übernimmt, was von selbst geht, und nennt, was neu bereitliegt. (Text, Fehler)
    fn lesepult_faelliges(&mut self) -> Vec<(String, bool)> {
        let mut meldungen = Vec::new();
        let gelesen: Vec<Arc<Uebergabe>> = self
            .lesepult
            .dateien
            .values()
            .filter_map(|d| match &d.zustand {
                Dateizustand::Da(u) => Some(u.clone()),
                _ => None,
            })
            .collect();
        for u in gelesen {
            if self.lesepult.gescheitert.contains(&u.pruefsumme) {
                continue;
            }
            let lage = match self.projekt.lesepult_lage(&u) {
                Ok(l) => l,
                Err(e) => {
                    self.lesepult.gescheitert.insert(u.pruefsumme.clone());
                    meldungen.push((format!("{}: {e}", self.name), true));
                    continue;
                }
            };
            match lage {
                Lage::Uebernehmen { automatisch: true } => {
                    // Eingaben gelten dem Stand, der zu sehen ist: erst danach
                    if self.offene_eingabe().is_some() || self.lesepult.vorschau.is_some() {
                        continue;
                    }
                    if let Err(e) = self.ist_aktuell() {
                        meldungen.push((e, false));
                        continue;
                    }
                    match self.lesepult_uebernehmen(&u, None) {
                        Ok(b) => meldungen.extend(self.bericht_text(&b).map(|t| (t, false))),
                        Err(e) => {
                            self.lesepult.gescheitert.insert(u.pruefsumme.clone());
                            meldungen.push((
                                trf!(
                                    "{}: Übernahme aus dem Lesepult gescheitert. {e}",
                                    "{}: taking over from Lesepult failed. {e}",
                                    self.name
                                ),
                                true,
                            ));
                        }
                    }
                }
                Lage::Neu { .. } | Lage::NichtNeuer | Lage::Uebernehmen { .. }
                    if self.lesepult.gemeldet.insert(u.pruefsumme.clone()) =>
                {
                    let was = if lage == Lage::NichtNeuer {
                        tr!(
                            "ist nicht neuer als das schon Eingelesene",
                            "is not newer than what has already been read in"
                        )
                    } else {
                        tr!("liegt zum Einlesen bereit", "is ready to be read in")
                    };
                    meldungen.push((
                        trf!(
                            "{}: „{}“ aus dem Lesepult {was}. Ansehen unter „Prüfen › Aus Lesepult“.", "{}: “{}” from Lesepult {was}. View under “Review › From Lesepult”.",
                            self.name,
                            u.titel()
                        ),
                        false,
                    ));
                }
                Lage::Rueckgabe if self.lesepult.gemeldet.insert(u.pruefsumme.clone()) => {
                    meldungen.push((
                        trf!(
                            "{}: Aus dem Lesepult kommt „{}“ zurück. Ansehen unter „Prüfen › Aus Lesepult“.",
                            "{}: “{}” comes back from Lesepult. See “Review › From Lesepult”.",
                            self.name,
                            u.titel()
                        ),
                        false,
                    ));
                }
                Lage::FremdeAusleihe if self.lesepult.gemeldet.insert(u.pruefsumme.clone()) => {
                    meldungen.push((format!("{}: {}", self.name, fremde_ausleihe(&u)), true));
                }
                _ => {}
            }
        }
        if let Err(e) = self.lesepult_angebote() {
            meldungen.push((e.to_string(), true));
        }
        meldungen
    }

    /// „Haselbronn: 7 Einträge aus dem Lesepult neu, 2 geändert. 1 Frage …“. Nichts, wenn sich
    /// nichts geändert hat.
    fn bericht_text(&self, b: &Bericht) -> Option<String> {
        if b.neu + b.geaendert + b.fragen == 0 {
            return None;
        }
        let mut teile = Vec::new();
        if b.neu > 0 {
            teile.push(anzahl(
                b.neu,
                tr!("neuer Eintrag", "new entry"),
                tr!("neue Einträge", "new entries"),
            ));
        }
        if b.geaendert > 0 {
            teile.push(anzahl(
                b.geaendert,
                tr!("geänderter", "changed"),
                tr!("geänderte", "changed"),
            ));
        }
        let mut s = format!("{}: ", self.name);
        s.push_str(&if teile.is_empty() {
            tr!(
                "Aus dem Lesepult nichts Neues.",
                "Nothing new from Lesepult."
            )
            .to_string()
        } else {
            trf!(
                "{} aus dem Lesepult übernommen.",
                "{} taken over from Lesepult.",
                teile.join(", ")
            )
        });
        if b.fragen > 0 {
            s.push_str(&trf!(
                " {} unter „Prüfen › Aus Lesepult“.",
                " {} under “Review › From Lesepult”.",
                anzahl(
                    b.fragen,
                    tr!("Frage", "question"),
                    tr!("Fragen", "questions")
                )
            ));
        }
        Some(s)
    }

    /// Dateien, die jetzt zu lesen sind; sie gelten danach als in Arbeit.
    fn lesepult_zu_lesen(&mut self) -> Vec<PathBuf> {
        let da = uebergabedateien(&self.pfad);
        self.lesepult.dateien.retain(|p, _| da.contains(p));
        let mut aus = Vec::new();
        for pfad in da {
            let Ok(m) = pfad.metadata() else { continue };
            let (groesse, zeit) = (m.len(), m.modified().ok());
            let versuche = match self.lesepult.dateien.get(&pfad) {
                Some(d) if (d.groesse, d.zeit) == (groesse, zeit) => match d.zustand {
                    Dateizustand::Warten(ab) if Instant::now() >= ab => d.versuche,
                    _ => continue,
                },
                _ => 0,
            };
            self.lesepult.dateien.insert(
                pfad.clone(),
                Datei {
                    groesse,
                    zeit,
                    versuche,
                    zustand: Dateizustand::Lesend,
                },
            );
            aus.push(pfad);
        }
        aus
    }
}

/// Alle Dateien, die jetzt zu lesen sind: (Projektdatei, Übergabedatei).
pub fn auftraege(app: &mut App) -> Vec<(PathBuf, PathBuf)> {
    app.tabs
        .iter_mut()
        .filter_map(|t| match t {
            Tab::Projekt(p) => Some(p),
            Tab::Start => None,
        })
        .flat_map(|p| {
            let projekt = p.pfad.clone();
            p.lesepult_zu_lesen()
                .into_iter()
                .map(move |d| (projekt.clone(), d))
        })
        .collect()
}

/// Liest eine Übergabedatei. Blockiert.
pub fn gelesen(projekt: PathBuf, datei: PathBuf, von_hand: bool) -> Message {
    let ergebnis = lesen(&datei).map(Arc::new);
    Message::Lesepult(Nachricht::Gelesen {
        projekt,
        datei,
        von_hand,
        ergebnis,
    })
}

fn lesen_lassen(projekt: PathBuf, datei: PathBuf, von_hand: bool) -> Task<Message> {
    let (p, d) = (projekt.clone(), datei.clone());
    Task::perform(
        crate::task::blockierend(move || Ok(gelesen(p, d, von_hand))),
        move |r| {
            r.unwrap_or_else(|e| {
                let name = datei
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                Message::Lesepult(Nachricht::Gelesen {
                    projekt: projekt.clone(),
                    datei: datei.clone(),
                    von_hand,
                    ergebnis: Err(Lesefehler::Datei(name, e)),
                })
            })
        },
    )
}

/// Bei jedem Takt: neue Dateien lesen lassen, Fälliges übernehmen, in allen Tabs.
pub fn nachsehen(app: &mut App) -> Task<Message> {
    let auftraege = auftraege(app);
    faelliges(app);
    Task::batch(
        auftraege
            .into_iter()
            .map(|(p, d)| lesen_lassen(p, d, false)),
    )
}

fn faelliges(app: &mut App) {
    let meldungen: Vec<(String, bool)> = app
        .tabs
        .iter_mut()
        .filter_map(|t| match t {
            Tab::Projekt(p) if !p.lesepult.dateien.is_empty() => Some(p),
            _ => None,
        })
        .flat_map(|p| p.lesepult_faelliges())
        .collect();
    if meldungen.is_empty() {
        return;
    }
    let fehler = meldungen.iter().any(|m| m.1);
    let texte: Vec<String> = meldungen.into_iter().map(|m| m.0).collect();
    app.melden(texte.join(" "), fehler);
}

fn tab_mit<'a>(app: &'a mut App, projekt: &Path) -> Option<&'a mut ProjektTab> {
    app.tabs.iter_mut().find_map(|t| match t {
        Tab::Projekt(p) if p.pfad == projekt => Some(&mut **p),
        _ => None,
    })
}

/// Das Ergebnis des Lesens im richtigen Tab ablegen.
fn ablegen(
    app: &mut App,
    projekt: &Path,
    datei: PathBuf,
    von_hand: bool,
    ergebnis: Result<Arc<Uebergabe>, Lesefehler>,
) {
    let Some(p) = tab_mit(app, projekt) else {
        return;
    };
    if von_hand {
        let gelesen = ergebnis
            .map_err(|e| e.to_string())
            .and_then(|u| von_hand_oeffnen(p, datei, u));
        match gelesen {
            Ok(Some(text)) => app.melden(text, false),
            Ok(None) => app.meldung = None,
            Err(e) => app.melden(e, true),
        }
        return;
    }
    let name = p.name.clone();
    let Some(d) = p.lesepult.dateien.get_mut(&datei) else {
        return;
    };
    let mut meldung = None;
    d.zustand = match ergebnis {
        Ok(u) => {
            d.versuche = 0;
            Dateizustand::Da(u)
        }
        Err(Lesefehler::Unvollstaendig(_)) if d.versuche + 1 < VERSUCHE => {
            d.versuche += 1;
            Dateizustand::Warten(Instant::now() + WARTEN)
        }
        Err(e) => {
            // Das Lesepult schreibt nach jeder Änderung neu; am Format ändert das nichts.
            let schon =
                matches!(e, Lesefehler::Format(..)) && !p.lesepult.gemeldet.insert(e.to_string());
            if !schon {
                meldung = Some(format!("{name}: {e}"));
            }
            Dateizustand::Aufgegeben(e.to_string())
        }
    };
    match meldung {
        Some(m) => app.melden(m, true),
        None => faelliges(app),
    }
}

/// Eine von Hand gewählte Datei: Vorschau, oder gleich übernehmen, wenn sie schon bekannt ist.
fn von_hand_oeffnen(
    p: &mut ProjektTab,
    datei: PathBuf,
    u: Arc<Uebergabe>,
) -> Result<Option<String>, String> {
    let lage = p.projekt.lesepult_lage(&u).map_err(|e| e.to_string())?;
    match lage {
        Lage::AnderesZiel => Err(trf!(
            "„{}“ ist im Lesepult für eine andere Projektdatei bestimmt, nicht für „{}“. Bitte das richtige Dorf öffnen oder im Lesepult dieses auswählen.",
            "In Lesepult, “{}” is meant for another project file, not for “{}”. Please open the right village or choose this one in Lesepult.",
            u.titel(),
            p.name
        )),
        Lage::FremdeAusleihe => Err(fremde_ausleihe(&u)),
        Lage::Unveraendert => Ok(Some(trf!(
            "„{}“ ist schon eingelesen.",
            "“{}” has already been read in.",
            u.titel()
        ))),
        Lage::Rueckgabe => {
            rueckgabe_ansehen(p, u)?;
            zeigen(p);
            Ok(None)
        }
        Lage::Neu { ziel_passt } => {
            vorschau_oeffnen(p, u, ziel_passt)?;
            Ok(None)
        }
        Lage::NichtNeuer => {
            // bleibt wie eine gefundene Datei liegen, bis der Mensch entscheidet
            p.lesepult.gemeldet.insert(u.pruefsumme.clone());
            p.lesepult.dateien.insert(
                datei,
                Datei {
                    groesse: 0,
                    zeit: None,
                    versuche: 0,
                    zustand: Dateizustand::Da(u),
                },
            );
            p.lesepult_laden().map_err(|e| e.to_string())?;
            zeigen(p);
            Ok(None)
        }
        Lage::Uebernehmen { .. } => {
            let b = p.lesepult_uebernehmen(&u, None)?;
            Ok(Some(p.bericht_text(&b).unwrap_or_else(|| {
                trf!("„{}“: nichts Neues.", "“{}”: nothing new.", u.titel())
            })))
        }
    }
}

fn fremde_ausleihe(u: &Uebergabe) -> String {
    trf!(
        "„{}“ ist aus der Hausgeschichte ins Lesepult umgezogen, aber dieses Projekt weiß davon nichts. Gehört die Quelle zu einem anderen Dorf, bitte dort öffnen. Ist der Umzug rückgängig gemacht worden, bitte neu umziehen.",
        "“{}” was moved from Hausgeschichte to Lesepult, but this project knows nothing about it. If the source belongs to another village, please open it there. If the move was undone, please move it again.",
        u.titel()
    )
}

fn rueckgabe_ansehen(p: &mut ProjektTab, u: Arc<Uebergabe>) -> Result<(), String> {
    let r = p.projekt.ausleihe_vorschau(&u).map_err(|e| e.to_string())?;
    p.lesepult.rueckgabe = Some((u, r));
    Ok(())
}

/// Dateiname für eine umziehende Quelle.
fn umzug_name(titel: &str) -> String {
    let name: String = titel
        .chars()
        .map(|c| {
            if "<>:\"/\\|?*".contains(c) || c.is_control() {
                '-'
            } else {
                c
            }
        })
        .collect();
    format!("{}.lesepult", name.trim())
}

/// Der Punkt in „B. VII 1“ ist keine Endung: anhängen, nicht ersetzen.
fn als_lesepult(ziel: PathBuf) -> PathBuf {
    if ziel
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("lesepult"))
    {
        return ziel;
    }
    let mut name = ziel.into_os_string();
    name.push(".lesepult");
    name.into()
}

fn zeigen(p: &mut ProjektTab) {
    p.workspace = Workspace::Pruefen;
    p.pruef_art = PruefArt::Lesepult;
    p.zaehlungen_offen = false;
}

fn vorschau_oeffnen(p: &mut ProjektTab, u: Arc<Uebergabe>, ziel_passt: bool) -> Result<(), String> {
    let vorschau = p.projekt.lesepult_vorschau(&u).map_err(|e| e.to_string())?;
    p.lesepult.vorschau = Some(Einlesen {
        zuordnung: vorschau.zuordnung(),
        vorschau,
        uebergabe: u,
        ohne_ziel: !ziel_passt,
    });
    Ok(())
}

pub fn update(app: &mut App, n: Nachricht) -> Task<Message> {
    match n {
        Nachricht::Waehlen => {
            return Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .set_title(tr!(
                            "Übergabedatei aus dem Lesepult wählen",
                            "Choose handover file from Lesepult"
                        ))
                        .add_filter(
                            tr!("Übergabe aus dem Lesepult", "Handover from Lesepult"),
                            &["json"],
                        )
                        .pick_file()
                        .await
                        .map(|h| h.path().to_path_buf())
                },
                |d| Message::Lesepult(Nachricht::Gewaehlt(d)),
            );
        }
        Nachricht::Gewaehlt(datei) => {
            let Some((datei, p)) = datei.zip(app.projekt()) else {
                return Task::none();
            };
            let projekt = p.pfad.clone();
            app.datei_offen = false;
            app.melden(
                tr!(
                    "Die Übergabedatei wird gelesen …",
                    "Reading the handover file …"
                ),
                false,
            );
            return lesen_lassen(projekt, datei, true);
        }
        Nachricht::Umziehen(quelle) => {
            let Some(q) = app
                .projekt()
                .and_then(|p| p.quellen.iter().find(|q| q.id == quelle))
            else {
                return Task::none();
            };
            let vorschlag = umzug_name(&q.titel);
            return Task::perform(
                async move {
                    rfd::AsyncFileDialog::new()
                        .set_title(tr!(
                            "Quelle für das Lesepult speichern",
                            "Save source for Lesepult"
                        ))
                        .set_file_name(vorschlag)
                        .add_filter(tr!("Lesepult-Projekt", "Lesepult project"), &["lesepult"])
                        .save_file()
                        .await
                        .map(|h| h.path().to_path_buf())
                },
                move |z| Message::Lesepult(Nachricht::UmziehenNach(quelle, z)),
            );
        }
        Nachricht::Gelesen {
            projekt,
            datei,
            von_hand,
            ergebnis,
        } => {
            ablegen(app, &projekt, datei, von_hand, ergebnis);
            return Task::none();
        }
        n => {
            let Some(p) = app.projekt_mut() else {
                return Task::none();
            };
            match klick(p, n) {
                Ok(Some(text)) => app.melden(text, false),
                Ok(None) => {}
                Err(e) => app.melden(e, true),
            }
        }
    }
    Task::none()
}

fn angebot(p: &ProjektTab, summe: &str) -> Option<Angebot> {
    let mut alle = p.lesepult.angebote.iter();
    alle.find(|a| a.uebergabe.pruefsumme == summe).cloned()
}

fn klick(p: &mut ProjektTab, n: Nachricht) -> Result<Option<String>, String> {
    let kern = |e: kern::Fehler| e.to_string();
    match n {
        Nachricht::Ansehen(summe) => {
            if let Some(a) = angebot(p, &summe) {
                if a.lage == Lage::Rueckgabe {
                    rueckgabe_ansehen(p, a.uebergabe)?;
                    return Ok(None);
                }
                let ziel_passt = matches!(a.lage, Lage::Neu { ziel_passt: true });
                vorschau_oeffnen(p, a.uebergabe, ziel_passt)?;
            }
        }
        Nachricht::Quelle(band, quelle) => {
            if let Some(v) = &mut p.lesepult.vorschau {
                v.zuordnung.baende.insert(band, quelle);
            }
        }
        Nachricht::Zaehlung(name, zaehlung) => {
            if let Some(v) = &mut p.lesepult.vorschau {
                v.zuordnung.zaehlungen.insert(name, zaehlung);
            }
        }
        Nachricht::Automatisch(an) => {
            if let Some(v) = &mut p.lesepult.vorschau {
                v.zuordnung.automatisch = an;
            }
        }
        Nachricht::Abbrechen => p.lesepult.vorschau = None,
        Nachricht::Einlesen => {
            let Some(v) = &p.lesepult.vorschau else {
                return Ok(None);
            };
            let (u, z) = (v.uebergabe.clone(), v.zuordnung.clone());
            let b = p.lesepult_uebernehmen(&u, Some(&z))?;
            p.lesepult.vorschau = None;
            zeigen(p);
            return Ok(Some(trf!(
                "{} Strg+Z nimmt es zurück.",
                "{} Ctrl+Z undoes it.",
                p.bericht_text(&b).unwrap_or_else(|| tr!(
                    "Eingelesen, die Datei enthält noch keine Einträge.",
                    "Read in; the file does not contain any entries yet."
                )
                .into())
            )));
        }
        Nachricht::Uebernehmen(summe) => {
            if let Some(a) = angebot(p, &summe) {
                p.lesepult.gescheitert.remove(&summe);
                let b = p.lesepult_uebernehmen(&a.uebergabe, None)?;
                return Ok(Some(p.bericht_text(&b).unwrap_or_else(|| {
                    tr!(
                        "Übernommen, geändert hat sich nichts.",
                        "Taken over, nothing has changed."
                    )
                    .into()
                })));
            }
        }
        Nachricht::Uebergehen(summe) => {
            if let Some(a) = angebot(p, &summe) {
                p.aendern(
                    tr!(
                        "Übergabe aus dem Lesepult übergehen",
                        "Skip handover from Lesepult"
                    ),
                    |pr| pr.lesepult_uebergehen(&a.uebergabe),
                )?;
                p.lesepult_laden().map_err(kern)?;
            }
        }
        Nachricht::Schalter(herkunft, an) => {
            p.projekt
                .lesepult_automatisch(&herkunft, an)
                .map_err(kern)?;
            p.lesepult_laden().map_err(kern)?;
        }
        Nachricht::Antworten(frage, antwort) => {
            let projekt = p.projekt.lesepult_frage_herkunft(frage).map_err(kern)?;
            let erneut = p.aendern(
                tr!(
                    "Frage aus dem Lesepult beantworten",
                    "Answer question from Lesepult"
                ),
                |pr| pr.lesepult_antworten(frage, &antwort),
            )?;
            p.neu_laden_mit_stellen()?;
            if erneut {
                return erneut_uebernehmen(p, projekt.as_deref());
            }
        }
        Nachricht::EntfernenFragen(herkunft) => {
            p.lesepult.entfernen = match herkunft {
                Some(h) => {
                    let e = p.projekt.lesepult_entfernen_vorschau(&h).map_err(kern)?;
                    Some((h, e))
                }
                None => None,
            };
        }
        Nachricht::Entfernen(herkunft) => {
            p.lesepult.entfernen = None;
            let titel = p
                .lesepult
                .projekte
                .iter()
                .find(|x| x.herkunft == herkunft)
                .map(|x| x.titel.clone())
                .unwrap_or_default();
            let e = p.aendern(
                &trf!(
                    "Lesepult-Projekt entfernen ({titel})",
                    "Remove Lesepult project ({titel})"
                ),
                |pr| pr.lesepult_entfernen(&herkunft),
            )?;
            p.neu_laden_mit_stellen()?;
            return Ok(Some(trf!(
                "„{titel}“ entfernt: {}. Strg+Z holt es zurück.",
                "“{titel}” removed: {}. Ctrl+Z brings it back.",
                anzahl(
                    e.fundstellen,
                    tr!("Fundstelle", "source entry"),
                    tr!("Fundstellen", "source entries")
                )
            )));
        }
        Nachricht::UmziehenNach(quelle, Some(ziel)) => {
            let ziel = als_lesepult(ziel);
            sichern(p, "")?;
            let u = p.aendern(
                tr!("Quelle ins Lesepult umziehen", "Move source to Lesepult"),
                |pr| pr.quelle_umziehen(quelle, &ziel),
            )?;
            p.neu_laden_mit_stellen()?;
            return Ok(Some(trf!(
                "„{}“ mit {} liegt unter {}. Im Lesepult öffnen, dort weiterbearbeiten und wieder übergeben. Hier bleibt bis dahin alles, wie es ist.",
                "“{}” with {} is at {}. Open it in Lesepult, keep working on it there and hand it over again. Until then everything here stays as it is.",
                u.titel,
                anzahl(
                    u.fundstellen,
                    tr!("Fundstelle", "source entry"),
                    tr!("Fundstellen", "source entries")
                ),
                ziel.display()
            )));
        }
        Nachricht::RueckgabeSchliessen => p.lesepult.rueckgabe = None,
        Nachricht::Zuruecknehmen => {
            let Some((u, _)) = &p.lesepult.rueckgabe else {
                return Ok(None);
            };
            let u = u.clone();
            sichern(p, u.herkunft())?;
            let r = p.aendern(
                &trf!(
                    "Aus dem Lesepult zurücknehmen ({})",
                    "Take back from Lesepult ({})",
                    u.titel()
                ),
                |pr| pr.ausleihe_zuruecknehmen(&u),
            )?;
            p.neu_laden_mit_stellen()?;
            let n = zahl_der_aenderungen(&r);
            return Ok(Some(trf!(
                "„{}“: {} übernommen. Strg+Z nimmt es zurück.",
                "“{}”: {} taken over. Ctrl+Z reverts it.",
                r.titel,
                anzahl(n, tr!("Änderung", "change"), tr!("Änderungen", "changes"))
            )));
        }
        _ => {}
    }
    Ok(None)
}

/// Kopie der Projektdatei; ohne sie wird nichts umgezogen und nichts zurückgenommen.
fn sichern(p: &mut ProjektTab, herkunft: &str) -> Result<(), String> {
    p.projekt
        .lesepult_sichern(herkunft)
        .map(|_| ())
        .map_err(|e| {
            trf!(
                "Keine Sicherung möglich, deshalb nichts geändert: {e}",
                "No backup possible, so nothing was changed: {e}"
            )
        })
}

fn zahl_der_aenderungen(r: &Rueckgabe) -> usize {
    r.umgeordnet + r.aenderungen.iter().map(|a| a.anzahl).sum::<usize>()
}

/// Nach einer Antwort, die erst jetzt Einträge zuordnen lässt: dieselbe Datei noch einmal.
fn erneut_uebernehmen(
    p: &mut ProjektTab,
    herkunft: Option<&str>,
) -> Result<Option<String>, String> {
    let u = p.lesepult.dateien.values().find_map(|d| match &d.zustand {
        Dateizustand::Da(u) if Some(u.herkunft()) == herkunft => Some(u.clone()),
        _ => None,
    });
    let Some(u) = u else {
        return Ok(Some(
            tr!("Gemerkt. Die Einträge kommen mit der nächsten Übergabe aus dem Lesepult; oder über „Datei › Aus Lesepult einlesen …“ die Datei noch einmal wählen.", "Noted. The entries come with the next handover from Lesepult; or choose the file once more with “File › Read in from Lesepult …”.")
                .into(),
        ));
    };
    let b = p.lesepult_uebernehmen(&u, None)?;
    Ok(p.bericht_text(&b))
}

// ---- Ansichten

/// Kennzeichen einer Fundstelle aus dem Lesepult.
pub fn marke<'a>(offen: bool) -> Element<'a, Message> {
    let name = if offen {
        tr!("offen im Lesepult", "open in Lesepult")
    } else {
        tr!("aus Lesepult", "from Lesepult")
    };
    container(text(name).size(12).font(stil::SANS_HALBFETT))
        .padding([2, 8])
        .style(move |theme| {
            if offen {
                stil::pruefen_marke(theme)
            } else {
                iced::widget::container::Style {
                    border: stil::rand(stil::GEDAEMPFT, 1.0, 4.0),
                    text_color: Some(stil::GEDAEMPFT),
                    ..Default::default()
                }
            }
        })
        .into()
}

fn knopf<'a>(
    name: impl text::IntoFragment<'a>,
    primaer: bool,
    n: Nachricht,
) -> Element<'a, Message> {
    button(t(name))
        .padding([6, 12])
        .style(if primaer {
            stil::knopf_primaer
        } else {
            stil::knopf
        })
        .on_press(Message::Lesepult(n))
        .into()
}

fn absatz<'a>(s: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(s).size(14).font(stil::SANS).style(stil::text2)
}

fn karte<'a>(inhalt: iced::widget::Column<'a, Message>) -> Element<'a, Message> {
    container(inhalt.spacing(10))
        .padding([14, 16])
        .width(Length::Fill)
        .style(stil::karte)
        .into()
}

fn seitenleiste(p: &ProjektTab) -> Element<'_, Message> {
    let mut projekte = column![].spacing(18);
    for x in &p.lesepult.projekte {
        let herkunft = x.herkunft.clone();
        projekte = projekte.push(
            column![
                halbfett(x.titel.as_str(), 14),
                klein(trf!(
                    "{} · zuletzt {}",
                    "{} · last {}",
                    anzahl(
                        x.fundstellen,
                        tr!("Fundstelle", "source entry"),
                        tr!("Fundstellen", "source entries")
                    ),
                    crate::ki::zeit(&x.eingelesen)
                )),
                checkbox(x.automatisch)
                    .label(tr!(
                        "Änderungen von selbst übernehmen",
                        "Take over changes automatically"
                    ))
                    .on_toggle(move |an| {
                        Message::Lesepult(Nachricht::Schalter(herkunft.clone(), an))
                    })
                    .font(stil::SANS)
                    .text_size(14)
                    .size(16)
                    .style(stil::kaestchen),
                button(
                    text(tr!("Wieder entfernen …", "Remove again …"))
                        .size(13)
                        .font(stil::SANS)
                )
                .padding([4, 8])
                .style(stil::knopf)
                .on_press(Message::Lesepult(Nachricht::EntfernenFragen(Some(
                    x.herkunft.clone()
                )))),
            ]
            .spacing(6),
        );
    }
    if p.lesepult.projekte.is_empty() {
        projekte = projekte.push(klein(tr!(
            "Noch nichts eingelesen.",
            "Nothing read in yet."
        )));
    }
    container(column![
        container(crate::namen::umschalter(p)).padding(12),
        ui::linie(),
        scrollable(projekte.padding([14, 14])).height(Length::Fill),
        ui::linie(),
        container(knopf(
            tr!("Datei einlesen …", "Read in file …"),
            false,
            Nachricht::Waehlen
        ))
        .padding(12),
    ])
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn angebot_karte<'a>(a: &'a Angebot) -> Element<'a, Message> {
    let u = &a.uebergabe;
    let summe = || u.pruefsumme.clone();
    let (erklaerung, knoepfe) = match a.lage {
        Lage::Neu { .. } => (
            tr!(
                "Noch nie hier eingelesen. Die Vorschau zeigt, was hineinkommt und wohin.",
                "Never read in here. The preview shows what comes in and where it goes."
            ),
            row![knopf(
                tr!("Ansehen …", "View …"),
                true,
                Nachricht::Ansehen(summe())
            )],
        ),
        Lage::NichtNeuer => (
            tr!(
                "Diese Datei ist älter als das schon Eingelesene, oder sie kommt von einem anderen Rechner mit anderem Stand. Beim Übernehmen kann Neueres wieder auf den älteren Stand kommen.",
                "This file is older than what has already been read in, or it comes from another computer with a different state. Taking it over may return newer data to the older state."
            ),
            row![
                knopf(
                    tr!("So lassen", "Leave as is"),
                    true,
                    Nachricht::Uebergehen(summe())
                ),
                knopf(
                    tr!("Trotzdem übernehmen", "Take over anyway"),
                    false,
                    Nachricht::Uebernehmen(summe())
                ),
            ],
        ),
        Lage::Rueckgabe => (
            tr!(
                "Eine Quelle von hier, im Lesepult bearbeitet. Erst ansehen, was sich ändert.",
                "A source from here, edited in Lesepult. First view what changes."
            ),
            row![knopf(
                tr!("Ansehen …", "View …"),
                true,
                Nachricht::Ansehen(summe())
            )],
        ),
        _ => (
            tr!(
                "Neuer als das Eingelesene.",
                "Newer than what has been read in."
            ),
            row![knopf(
                tr!("Übernehmen", "Take over"),
                true,
                Nachricht::Uebernehmen(summe())
            )],
        ),
    };
    karte(column![
        column![
            klein(trf!(
                "Übergabe {} vom {}",
                "Handover {} of {}",
                u.nummer,
                crate::ki::zeit(u.erzeugt.get(..16).unwrap_or(&u.erzeugt))
            )),
            halbfett(u.titel(), 16),
            absatz(erklaerung),
        ]
        .spacing(3),
        knoepfe.spacing(8),
    ])
}

/// Höchstens so viele Zeilen je Liste in der Vorschau einer Rückgabe.
const ZEILEN_MAX: usize = 200;

/// Vorschau: was sich durch die Rückgabe ändert, und was hier bleibt.
fn rueckgabe_karte(r: &Rueckgabe) -> Element<'_, Message> {
    let n = zahl_der_aenderungen(r);
    let mut c = column![
        column![
            klein(tr!("Aus dem Lesepult zurück", "Back from Lesepult")),
            halbfett(r.titel.as_str(), 22),
            absatz(if n == 0 {
                tr!("Es hat sich nichts geändert.", "Nothing has changed.")
            } else if r.alles {
                tr!("Häuser, Originaltext, Bemerkungen und Zusammenführungen bleiben, wie sie sind. Die Schreibweise der Quelle steht weiter an jeder Nennung.", "Houses, original text, remarks and merges stay as they are. The spelling of the source remains with every mention.")
            } else {
                tr!("Nur Namen und Berufe kommen zurück. Alles andere bleibt, wie es ist.", "Only names and occupations come back. Everything else stays as it is.")
            }),
        ]
        .spacing(3)
    ];
    let mut liste = column![].spacing(6);
    for a in r.aenderungen.iter().take(ZEILEN_MAX) {
        let bei = match &a.wo {
            Some(wo) => wo.clone(),
            None if a.an_der_person() => anzahl(
                a.anzahl,
                tr!("Person", "person"),
                tr!("Personen", "persons"),
            ),
            None => trf!("{}-mal", "{} times", a.anzahl),
        };
        liste = liste.push(
            row![
                klein(a.feld_anzeige()).size(13).width(120),
                t(a.alt_anzeige()).width(Length::FillPortion(2)),
                halbfett(a.neu_anzeige(), 14).width(Length::FillPortion(2)),
                klein(bei).size(13).width(Length::FillPortion(2)),
            ]
            .spacing(10),
        );
    }
    if r.aenderungen.len() > ZEILEN_MAX {
        liste = liste.push(klein(trf!(
            "und {} weitere",
            "and {} more",
            r.aenderungen.len() - ZEILEN_MAX
        )));
    }
    if r.umgeordnet > 0 {
        liste = liste.push(klein(trf!(
            "Andere Reihenfolge der Personen: {}.",
            "Different order of persons: {}.",
            anzahl(
                r.umgeordnet,
                tr!("Fundstelle", "source entry"),
                tr!("Fundstellen", "source entries")
            )
        )));
    }
    if n > 0 {
        c = c.push(liste);
    }
    if !r.behalten.is_empty() {
        let mut b = column![t(tr!("Bleibt, wie es hier ist:", "Stays as it is here:"))].spacing(3);
        for z in r.behalten.iter().take(ZEILEN_MAX) {
            b = b.push(klein(z.as_str()));
        }
        if r.behalten.len() > ZEILEN_MAX {
            b = b.push(klein(trf!(
                "und {} weitere",
                "and {} more",
                r.behalten.len() - ZEILEN_MAX
            )));
        }
        c = c.push(b);
    }
    if r.offen > 0 {
        c = c.push(klein(trf!(
            "{} im Lesepult noch offen.",
            "{} still open in Lesepult.",
            anzahl(
                r.offen,
                tr!("Angabe ist", "detail is"),
                tr!("Angaben sind", "details are")
            )
        )));
    }
    let mut neu = Vec::new();
    if r.neue_personen > 0 {
        neu.push(anzahl(
            r.neue_personen,
            tr!("Person", "person"),
            tr!("Personen", "persons"),
        ));
    }
    if r.neue_gebaeude > 0 {
        neu.push(anzahl(
            r.neue_gebaeude,
            tr!("Gebäude", "building"),
            tr!("Gebäude", "buildings"),
        ));
    }
    if !neu.is_empty() {
        c = c.push(klein(trf!(
            "Im Lesepult neu und hier nicht angelegt: {}. Bitte hier an der Fundstelle ergänzen.",
            "New in Lesepult and not created here: {}. Please add them to the source entry here.",
            neu.join(", ")
        )));
    }
    if r.fehlen_dort > 0 {
        c = c.push(klein(trf!(
            "Im Lesepult gelöscht, hier noch da: {}.",
            "Deleted in Lesepult, still here: {}.",
            anzahl(
                r.fehlen_dort,
                tr!("Person oder Gebäude", "person or building"),
                tr!("Personen und Gebäude", "persons and buildings")
            )
        )));
    }
    karte(
        c.push(
            row![
                knopf(
                    if n == 0 {
                        tr!("Erledigt", "Done")
                    } else {
                        tr!("Übernehmen", "Take over")
                    },
                    true,
                    Nachricht::Zuruecknehmen
                ),
                knopf(
                    tr!("Später", "Later"),
                    false,
                    Nachricht::RueckgabeSchliessen
                ),
            ]
            .spacing(8),
        ),
    )
}

fn frage_karte<'a>(p: &'a ProjektTab, f: &'a Frage) -> Element<'a, Message> {
    let mut c = column![
        column![
            klein(f.projekt.as_str()),
            halbfett(f.ueberschrift.as_str(), 16),
            absatz(f.erklaerung.as_str()),
        ]
        .spacing(3)
    ];
    if !f.staende.is_empty() {
        let mut staende = column![].spacing(6);
        for (wo, wert) in &f.staende {
            staende = staende.push(
                row![
                    klein(wo.as_str()).size(13).width(80),
                    t(wert.as_str()).width(Length::Fill)
                ]
                .spacing(10),
            );
        }
        c = c.push(staende);
    }
    let mut knoepfe = row![].spacing(8);
    for (i, (antwort, name)) in f.antworten.iter().enumerate() {
        knoepfe = knoepfe.push(knopf(
            name.as_str(),
            i == 0,
            Nachricht::Antworten(f.id, antwort.clone()),
        ));
    }
    if let Some(id) = f.fundstelle
        && p.projekt.fundstelle(id).is_ok_and(|x| x.is_some())
    {
        knoepfe = knoepfe.push(
            button(t(tr!("Fundstelle ansehen", "View source entry")))
                .padding([6, 12])
                .style(stil::flach)
                .on_press(Message::FundstelleBearbeiten(id)),
        );
    }
    karte(c.push(knoepfe.wrap().vertical_spacing(8)))
}

/// Höchstens so viele Fragen auf einmal; die nächsten rücken nach.
const FRAGEN_MAX: usize = 50;

pub fn teile(p: &ProjektTab) -> Vec<Teil<'_>> {
    let l = &p.lesepult;
    let mut mitte = column![].spacing(14);
    if let Some((herkunft, e)) = &l.entfernen
        && let Some(x) = l.projekte.iter().find(|x| x.herkunft == *herkunft)
    {
        let mut c = column![
            halbfett(
                trf!("„{}“ wieder entfernen?", "Remove “{}” again?", x.titel),
                16
            ),
            absatz(trf!(
                "Alles daraus verschwindet aus {}: {}. Quellen, die nie im Lesepult waren, bleiben.",
                "Everything from it disappears from {}: {}. Sources that were never in Lesepult stay.",
                p.name,
                anzahl(
                    e.fundstellen,
                    tr!("Fundstelle", "source entry"),
                    tr!("Fundstellen", "source entries")
                )
            )),
        ];
        if !e.geaendert.is_empty() {
            let mut liste = column![t(trf!(
                "Hier von Hand geändert, geht mit verloren ({}):",
                "Changed here by hand, will be lost too ({}):",
                e.geaendert.len()
            ))]
            .spacing(3);
            for g in e.geaendert.iter().take(12) {
                liste = liste.push(klein(g.as_str()));
            }
            if e.geaendert.len() > 12 {
                liste = liste.push(klein(trf!(
                    "und {} weitere",
                    "and {} more",
                    e.geaendert.len() - 12
                )));
            }
            c = c.push(liste);
        }
        mitte = mitte.push(karte(
            c.push(
                row![
                    knopf(
                        tr!("Entfernen", "Remove"),
                        true,
                        Nachricht::Entfernen(herkunft.clone())
                    ),
                    knopf(
                        tr!("Abbrechen", "Cancel"),
                        false,
                        Nachricht::EntfernenFragen(None)
                    ),
                ]
                .spacing(8),
            ),
        ));
    }
    if let Some((_, r)) = &l.rueckgabe {
        mitte = mitte.push(rueckgabe_karte(r));
    }
    let mut nicht_gelesen = false;
    for d in l.dateien.values() {
        if let Dateizustand::Aufgegeben(warum) = &d.zustand {
            nicht_gelesen = true;
            mitte = mitte.push(karte(
                column![
                    halbfett(tr!("Nicht eingelesen", "Not read in"), 16),
                    absatz(warum.as_str())
                ]
                .spacing(3),
            ));
        }
    }
    // was gerade angesehen wird, steht schon darüber
    let offen = l.rueckgabe.as_ref().map(|(u, _)| u.pruefsumme.as_str());
    let angebote = l.angebote.iter();
    for a in angebote.filter(|a| Some(a.uebergabe.pruefsumme.as_str()) != offen) {
        mitte = mitte.push(angebot_karte(a));
    }
    if !l.fragen.is_empty() {
        mitte = mitte
            .push(halbfett(
                anzahl(l.fragen.len(), tr!("Frage", "question"), tr!("Fragen", "questions")),
                22,
            ))
            .push(absatz(
                tr!("Bis zur Antwort bleibt alles, wie es ist. Eine Antwort gilt, bis sich die Angabe im Lesepult wieder ändert.", "Until you answer, everything stays as it is. An answer holds until the detail changes again in Lesepult."),
            ));
        for f in l.fragen.iter().take(FRAGEN_MAX) {
            mitte = mitte.push(frage_karte(p, f));
        }
        if l.fragen.len() > FRAGEN_MAX {
            mitte = mitte.push(klein(trf!(
                "{} weitere folgen danach.",
                "{} more follow after this.",
                l.fragen.len() - FRAGEN_MAX
            )));
        }
    } else if l.angebote.is_empty()
        && l.entfernen.is_none()
        && l.rueckgabe.is_none()
        && !nicht_gelesen
    {
        let (kopf, satz) = if l.projekte.is_empty() {
            (
                tr!("Noch nichts aus dem Lesepult", "Nothing from Lesepult yet"),
                tr!(
                    "Liegt eine Übergabedatei neben der Projektdatei, erscheint sie hier. Sonst lässt sie sich unten in der Auswahl wählen.",
                    "If there is a handover file next to the project file, it appears here. Otherwise you can choose it at the bottom of the selection."
                ),
            )
        } else {
            (
                tr!("Keine Fragen", "No questions"),
                tr!(
                    "Alles aus dem Lesepult ist übernommen. Was dort noch unsicher ist, trägt hier den Vermerk „offen im Lesepult“ und wird dort geklärt.",
                    "Everything from Lesepult has been taken over. What is still uncertain there carries the note “open in Lesepult” here and is settled there."
                ),
            )
        };
        mitte = mitte.push(halbfett(kopf, 22)).push(absatz(satz));
    }
    vec![
        Teil::liste(seitenleiste(p)),
        Teil::mitte(
            tr!("Aus dem Lesepult", "From Lesepult"),
            scrollable(mitte.padding([20, 24]).max_width(900))
                .width(Length::Fill)
                .height(Length::Fill),
        ),
    ]
}

/// Eintrag einer Auswahlliste; ohne Nummer: neu anlegen.
#[derive(Debug, Clone, PartialEq)]
struct Wahl {
    id: Option<i64>,
    name: String,
}

impl std::fmt::Display for Wahl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

fn wahl_feld<'a>(
    neu: &str,
    vorhandene: impl Iterator<Item = (i64, String)>,
    gewaehlt: Option<i64>,
    nachricht: impl Fn(Option<i64>) -> Nachricht + 'a,
) -> Element<'a, Message> {
    let mut liste = vec![Wahl {
        id: None,
        name: neu.into(),
    }];
    liste.extend(vorhandene.map(|(id, name)| Wahl { id: Some(id), name }));
    let jetzt = liste.iter().find(|w| w.id == gewaehlt).cloned();
    pick_list(liste, jetzt, move |w: Wahl| {
        Message::Lesepult(nachricht(w.id))
    })
    .font(stil::SANS)
    .text_size(14)
    .padding([6, 10])
    .width(Length::Fill)
    .style(stil::auswahl)
    .into()
}

/// Vorschau vor dem ersten Einlesen eines Lesepult-Projekts.
pub fn vorschau<'a>(p: &'a ProjektTab, e: &'a Einlesen) -> Element<'a, Message> {
    let v = &e.vorschau;
    let zahl =
        |n: usize, wort: &'static str| column![halbfett(n.to_string(), 22), klein(wort)].spacing(2);
    let zeitraum = |von: Option<i32>, bis: Option<i32>| match (von, bis) {
        (Some(a), Some(b)) if a == b => a.to_string(),
        (Some(a), Some(b)) => format!("{a}–{b}"),
        (Some(a), None) => trf!("ab {a}", "from {a}"),
        (None, Some(b)) => trf!("bis {b}", "until {b}"),
        _ => tr!("ohne Jahr", "no year").into(),
    };
    let mut baende = column![
        halbfett(tr!("Bände", "Volumes"), 16),
        klein(tr!(
            "Jeder Band wird hier eine Quelle.",
            "Each volume becomes a source here."
        ))
    ]
    .spacing(8);
    for b in &v.baende {
        let gewaehlt = e.zuordnung.baende.get(&b.band).copied().flatten();
        let band = b.band.clone();
        baende = baende.push(ui::linie()).push(
            row![
                column![
                    t(b.band.as_str()),
                    klein(format!(
                        "{} · {}",
                        zeitraum(b.von, b.bis),
                        anzahl(
                            b.eintraege,
                            tr!("Eintrag", "entry"),
                            tr!("Einträge", "entries")
                        )
                    ))
                ]
                .width(Length::FillPortion(2)),
                container(wahl_feld(
                    tr!("Neue Quelle anlegen", "Create new source"),
                    p.quellen.iter().map(|q| (q.id, q.titel.clone())),
                    gewaehlt,
                    move |id| Nachricht::Quelle(band.clone(), id)
                ))
                .width(Length::FillPortion(3)),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        );
        let eigene = p
            .quellen
            .iter()
            .find(|q| Some(q.id) == gewaehlt)
            .filter(|q| q.fundstellen > 0);
        if let Some(q) = eigene {
            baende = baende.push(
                text(trf!(
                    "„{}“ hat schon {} von hier. Sind es dieselben Einträge, stehen ihre Angaben danach doppelt da. Ersetzt wird nichts.", "“{}” already has {} from here. If they are the same entries, their details will be there twice. Nothing is replaced.",
                    q.titel,
                    anzahl(q.fundstellen as usize, tr!("Fundstelle", "source entry"), tr!("Fundstellen", "source entries"))
                ))
                .size(13)
                .font(stil::SANS)
                .style(stil::bernstein),
            );
        }
    }
    let mut zaehlungen = column![
        halbfett(
            tr!("Zählungen der Hausnummern", "Numberings of the houses"),
            16
        ),
        klein(tr!(
            "Dieselbe Nummer kann in zwei Zählungen verschiedene Häuser meinen.",
            "The same number can mean different houses in two numberings."
        ))
    ]
    .spacing(8);
    for z in &v.zaehlungen {
        let name = z.name.clone();
        zaehlungen = zaehlungen.push(ui::linie()).push(
            row![
                t(z.name.as_str()).width(Length::FillPortion(2)),
                container(wahl_feld(
                    tr!("Neu anlegen", "Create new"),
                    p.zaehlungen.iter().map(|x| (x.id, x.name.clone())),
                    e.zuordnung.zaehlungen.get(&z.name).copied().flatten(),
                    move |id| Nachricht::Zaehlung(name.clone(), id)
                ))
                .width(Length::FillPortion(3)),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        );
    }
    let mut kopf = column![
        klein(tr!("Aus Lesepult einlesen", "Read in from Lesepult")),
        halbfett(trf!("„{}“ nach „{}“", "“{}” to “{}”", v.titel, p.name), 24),
    ]
    .spacing(4);
    if e.ohne_ziel {
        kopf = kopf.push(
            text(trf!(
                "Die Datei sagt nicht, für welches Dorf sie bestimmt ist. Bitte prüfen, ob „{}“ stimmt. Spätere Änderungen fragen deshalb jedes Mal nach.", "The file does not say which village it is meant for. Please check whether “{}” is right. Later changes will therefore ask every time.",
                p.name
            ))
            .size(13)
            .font(stil::SANS)
            .style(stil::bernstein),
        );
    }
    let mut seite = column![
        kopf,
        row![
            zahl(v.eintraege, tr!("Einträge", "entries")),
            zahl(v.nennungen, tr!("Nennungen", "Mentions")),
            zahl(v.haus_vermutet, tr!("Häuser erschlossen", "Houses inferred")),
            zahl(v.offen, tr!("noch offen im Lesepult", "still open in Lesepult")),
        ]
        .spacing(36),
        absatz(tr!("Vorhandene Quellen, Personen und die Besitzerfolge der Häuser ändern sich nicht. Was hier schon steht, wird mit niemandem von selbst verbunden, außer du hast es im Lesepult so entschieden.", "Existing sources, persons and the succession of owners do not change. What is already here is not linked to anyone automatically, unless you decided so in Lesepult.")),
        container(baende)
            .padding([16, 18])
            .width(Length::Fill)
            .style(stil::karte),
    ]
    .spacing(18);
    if !v.zaehlungen.is_empty() {
        seite = seite.push(
            container(zaehlungen)
                .padding([16, 18])
                .width(Length::Fill)
                .style(stil::karte),
        );
    }
    seite = seite
        .push(
            checkbox(e.zuordnung.automatisch)
                .label(tr!(
                    "Spätere Änderungen von selbst übernehmen, solange das Projekt offen ist",
                    "Take over later changes automatically while the project is open"
                ))
                .on_toggle(|an| Message::Lesepult(Nachricht::Automatisch(an)))
                .font(stil::SANS)
                .text_size(14)
                .size(16)
                .style(stil::kaestchen),
        )
        .push(klein(tr!(
            "Vorher entsteht eine Kopie der Projektdatei im selben Ordner.",
            "Before that, a copy of the project file is made in the same folder."
        )))
        .push(
            row![
                knopf(tr!("Einlesen", "Read in"), true, Nachricht::Einlesen),
                knopf(tr!("Abbrechen", "Cancel"), false, Nachricht::Abbrechen),
                Space::new().width(Length::Fill),
            ]
            .spacing(8),
        );
    scrollable(container(seite.padding([28, 40]).max_width(860)).width(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// „Eva Beispiel“, bei einem Kind ohne Namen „ohne Namen“.
fn name(n: &NennungDetail) -> String {
    let s = n.name();
    if s.is_empty() {
        tr!("ohne Namen", "no name").into()
    } else {
        s
    }
}

/// Steht, was hier nicht mitzählt, nur in Kirchenbüchern?
pub fn nur_kirchenbuecher(h: &HausAnsicht) -> bool {
    const ARTEN: [&str; 6] = [
        "Taufe",
        "Trauung",
        "Tod",
        "Konfirmation",
        "Jahrtag",
        "Notiz",
    ];
    h.quellen
        .iter()
        .flat_map(|q| &q.fundstellen)
        .filter(|f| !f.zaehlt())
        .filter_map(|f| f.lesepult.as_ref())
        .all(|l| ARTEN.contains(&l.art.as_str()))
}

/// Abschnitt im Haus: wer dort genannt ist, ohne mitzuzählen. `None` ohne Einträge.
pub fn genannt<'a>(h: &'a HausAnsicht, gewaehlt: Option<i64>) -> Option<Element<'a, Message>> {
    let mut eintraege: Vec<(&FundstelleDetail, &str)> = h
        .quellen
        .iter()
        .flat_map(|q| {
            q.fundstellen
                .iter()
                .map(|f| (f, q.als.as_deref().unwrap_or_default()))
        })
        .filter(|(f, _)| !f.zaehlt())
        .collect();
    if eintraege.is_empty() {
        return None;
    }
    let jahr = |f: &FundstelleDetail| f.nennungen.iter().find_map(|n| n.jahr);
    eintraege.sort_by_key(|(f, _)| jahr(f).unwrap_or(i32::MAX));
    let mut c = column![
        row![
            halbfett(
                if nur_kirchenbuecher(h) {
                    tr!("Genannt in Kirchenbüchern", "Named in church registers")
                } else {
                    tr!("Außerdem im Lesepult genannt", "Also named in Lesepult")
                },
                17
            ),
            klein(tr!(
                "Wer hier wohnte oder genannt ist, muss das Haus nicht besessen haben",
                "Whoever lived or is named here did not necessarily own the house"
            ))
            .width(Length::Fill),
        ]
        .spacing(14)
        .align_y(Alignment::Center)
    ]
    .spacing(10);
    for (f, als) in eintraege {
        let Some(l) = &f.lesepult else { continue };
        let mut personen = row![].spacing(6).align_y(Alignment::Center);
        for n in &f.nennungen {
            let aktiv = gewaehlt == Some(n.person_id);
            let wohnt = n
                .lesepult
                .as_ref()
                .is_none_or(|x| x.wohnt || x.wohnt_unbekannt);
            let mut zusatz: Vec<String> = Vec::new();
            if n.rolle != l.art {
                zusatz.push(anzeige::rolle(&n.rolle).into());
            }
            zusatz.extend(n.beruf.clone());
            if !wohnt {
                zusatz.push(tr!("wohnt nicht hier", "does not live here").into());
            }
            let mut inhalt = row![text(name(n)).size(14).font(stil::SANS)]
                .spacing(6)
                .align_y(Alignment::Center);
            if !zusatz.is_empty() {
                inhalt = inhalt.push(text(zusatz.join(", ")).size(12).font(stil::SANS).style(
                    move |_| text::Style {
                        color: Some(if aktiv {
                            stil::HELLBLAU
                        } else {
                            stil::GEDAEMPFT
                        }),
                    },
                ));
            }
            personen = personen.push(
                button(inhalt)
                    .padding([4, 10])
                    .style(stil::chip(aktiv))
                    .on_press(Message::NennungWaehlen(n.ereignis_id)),
            );
        }
        let mut rechts = column![personen.wrap().vertical_spacing(6)].spacing(4);
        if l.haus_vermutet {
            rechts = rechts.push(klein(match &l.haus_grund {
                Some(g) => trf!("Haus erschlossen: {g}", "House inferred: {g}"),
                None => tr!(
                    "Haus erschlossen, steht nicht im Eintrag",
                    "House inferred, not stated in the entry"
                )
                .into(),
            }));
            if f.gebaeude.iter().any(|g| g.zeile.is_some())
                || f.nennungen.iter().any(|n| kern::belegt_haus(&n.rolle))
            {
                rechts = rechts.push(klein(tr!(
                    "Zählt bei Besitzern und Werten mit, sobald das Haus im Lesepult bestätigt ist",
                    "Counts towards owners and values once the house is confirmed in Lesepult"
                )));
            }
        }
        if !als.is_empty() {
            rechts = rechts.push(klein(trf!("als {als}", "as {als}")));
        }
        c = c.push(ui::linie()).push(
            row![
                halbfett(
                    jahr(f).map_or_else(|| "–".to_string(), |j| j.to_string()),
                    14
                )
                .width(48),
                t(anzeige::rolle(&l.art)).width(92),
                rechts.width(Length::Fill),
                marke(f.lesepult_offen()),
                l.ki.as_ref().map(|_| crate::ki::marke(f.pruefstand, true)),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        );
    }
    Some(
        container(c)
            .padding([18, 20])
            .style(stil::karte)
            .width(Length::Fill)
            .into(),
    )
}

/// Was an einer Fundstelle aus dem Lesepult steht, statt eines Wortlauts.
pub fn angaben<'a>(f: &'a FundstelleDetail, person: i64) -> Element<'a, Message> {
    let mut c = column![].spacing(3);
    let mut zeile = |titel: &str, wert: String| {
        let alt = std::mem::replace(&mut c, column![]);
        c = alt.push(
            row![
                klein(titel.to_string()).width(96),
                text(wert).size(13).font(stil::SANS).width(Length::Fill)
            ]
            .spacing(8),
        );
    };
    let da = f.nennungen.iter().filter(|n| n.person_id == person);
    for n in da {
        let Some(l) = &n.lesepult else { continue };
        zeile(
            tr!("Genannt als", "Named as"),
            anzeige::rolle(l.rolle.as_deref().unwrap_or(&n.rolle)).into(),
        );
        if let Some(d) = &n.datum_text {
            zeile(tr!("Datum", "Date"), d.clone());
        }
        if let Some(o) = &n.name_original {
            zeile(tr!("Geschrieben", "Written"), o.clone());
        }
        if let Some(s) = &l.stand {
            zeile(tr!("Stand", "Status"), s.clone());
        }
        if let Some(z) = &n.zusatz {
            zeile(tr!("Zusatz", "Addition"), z.clone());
        }
        for a in &l.angaben {
            zeile(&a.name, a.wert.clone());
        }
        if let Some(o) = &l.herkunftsort {
            zeile(tr!("Aus", "From"), o.clone());
        }
        if let Some(e) = &l.erschlossen {
            zeile(tr!("Erschlossen", "Inferred"), e.clone());
        }
    }
    if let Some(l) = &f.lesepult
        && l.haus_vermutet
    {
        zeile(
            tr!("Haus", "House"),
            l.haus_grund.clone().map_or_else(
                || "erschlossen".into(),
                |g| trf!("erschlossen: {g}", "inferred: {g}"),
            ),
        );
    }
    for a in f.lesepult.iter().flat_map(|l| &l.angaben) {
        zeile(&a.name, a.wert.clone());
    }
    let andere: Vec<String> = f
        .nennungen
        .iter()
        .filter(|n| n.person_id != person)
        .map(|n| format!("{} ({})", name(n), anzeige::rolle(&n.rolle)))
        .collect();
    if !andere.is_empty() {
        zeile(tr!("Mit genannt", "Also named"), andere.join(", "));
    }
    let mut hinweise = column![].spacing(2);
    for n in f.nennungen.iter().filter(|n| n.person_id == person) {
        if let Some(l) = &n.lesepult {
            for h in ui::lesepult_hinweise(false, l.namenshilfe, l.nach_regel) {
                hinweise = hinweise.push(klein(h));
            }
        }
    }
    column![
        c,
        hinweise,
        klein(tr!(
            "Der Wortlaut steht im Lesepult, dort nach Band, Seite und Zeile.",
            "The wording is in Lesepult, there by volume, page and line."
        )),
    ]
    .spacing(6)
    .into()
}
