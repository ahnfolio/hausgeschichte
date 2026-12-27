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
    Aufgegeben,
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
    /// Was die Rückgabe einer ausgeliehenen Quelle ändern würde.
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
    /// Eine Quelle von hier zum Klären ans Lesepult geben: Ziel wählen, dann schreiben.
    Ausleihen(i64),
    AusleihenNach(i64, Option<PathBuf>),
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
        self.projekt
            .lesepult_sichern(u.herkunft())
            .map_err(|e| format!("Keine Sicherung möglich, deshalb nichts übernommen: {e}"))?;
        let bericht = self.aendern(&format!("Aus Lesepult übernehmen ({})", u.titel()), |pr| {
            pr.lesepult_uebernehmen(u, zuordnung)
        })?;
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
                                format!(
                                    "{}: Übernahme aus dem Lesepult gescheitert. {e}",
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
                        "ist nicht neuer als das schon Eingelesene"
                    } else {
                        "liegt zum Einlesen bereit"
                    };
                    meldungen.push((
                        format!(
                            "{}: „{}“ aus dem Lesepult {was}. Ansehen unter „Prüfen › Aus Lesepult“.",
                            self.name,
                            u.titel()
                        ),
                        false,
                    ));
                }
                Lage::Rueckgabe if self.lesepult.gemeldet.insert(u.pruefsumme.clone()) => {
                    meldungen.push((
                        format!(
                            "{}: Aus dem Lesepult kommt „{}“ zurück. Ansehen unter „Prüfen › Aus Lesepult“.",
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
            teile.push(anzahl(b.neu, "neuer Eintrag", "neue Einträge"));
        }
        if b.geaendert > 0 {
            teile.push(anzahl(b.geaendert, "geänderter", "geänderte"));
        }
        let mut s = format!("{}: ", self.name);
        s.push_str(&if teile.is_empty() {
            "Aus dem Lesepult nichts Neues.".to_string()
        } else {
            format!("{} aus dem Lesepult übernommen.", teile.join(", "))
        });
        if b.fragen > 0 {
            s.push_str(&format!(
                " {} unter „Prüfen › Aus Lesepult“.",
                anzahl(b.fragen, "Frage", "Fragen")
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
            meldung = Some(format!("{name}: {e}"));
            Dateizustand::Aufgegeben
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
        Lage::AnderesZiel => Err(format!(
            "„{}“ ist im Lesepult für eine andere Projektdatei bestimmt, nicht für „{}“. Bitte das richtige Dorf öffnen oder im Lesepult dieses auswählen.",
            u.titel(),
            p.name
        )),
        Lage::FremdeAusleihe => Err(fremde_ausleihe(&u)),
        Lage::Unveraendert => Ok(Some(format!("„{}“ ist schon eingelesen.", u.titel()))),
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
                format!("„{}“: nichts Neues.", u.titel())
            })))
        }
    }
}

fn fremde_ausleihe(u: &Uebergabe) -> String {
    format!(
        "„{}“ ist eine ausgeliehene Quelle, aber dieses Projekt weiß davon nichts. Gehört sie zu einem anderen Dorf, bitte dort öffnen. Ist das Ausleihen rückgängig gemacht worden, bitte neu ausleihen.",
        u.titel()
    )
}

fn rueckgabe_ansehen(p: &mut ProjektTab, u: Arc<Uebergabe>) -> Result<(), String> {
    let r = p.projekt.ausleihe_vorschau(&u).map_err(|e| e.to_string())?;
    p.lesepult.rueckgabe = Some((u, r));
    Ok(())
}

/// Dateiname für eine ausgeliehene Quelle.
fn ausleihe_name(titel: &str) -> String {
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
                        .set_title("Übergabedatei aus dem Lesepult wählen")
                        .add_filter("Übergabe aus dem Lesepult", &["json"])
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
            app.melden("Die Übergabedatei wird gelesen …", false);
            return lesen_lassen(projekt, datei, true);
        }
        Nachricht::Ausleihen(quelle) => {
            let Some(q) = app
                .projekt()
                .and_then(|p| p.quellen.iter().find(|q| q.id == quelle))
            else {
                return Task::none();
            };
            let vorschlag = ausleihe_name(&q.titel);
            return Task::perform(
                async move {
                    rfd::AsyncFileDialog::new()
                        .set_title("Quelle für das Lesepult speichern")
                        .set_file_name(vorschlag)
                        .add_filter("Lesepult-Projekt", &["lesepult"])
                        .save_file()
                        .await
                        .map(|h| h.path().to_path_buf())
                },
                move |z| Message::Lesepult(Nachricht::AusleihenNach(quelle, z)),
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
            return Ok(Some(format!(
                "{} Strg+Z nimmt es zurück.",
                p.bericht_text(&b)
                    .unwrap_or_else(|| "Eingelesen, die Datei enthält noch keine Einträge.".into())
            )));
        }
        Nachricht::Uebernehmen(summe) => {
            if let Some(a) = angebot(p, &summe) {
                p.lesepult.gescheitert.remove(&summe);
                let b = p.lesepult_uebernehmen(&a.uebergabe, None)?;
                return Ok(Some(p.bericht_text(&b).unwrap_or_else(|| {
                    "Übernommen, geändert hat sich nichts.".into()
                })));
            }
        }
        Nachricht::Uebergehen(summe) => {
            if let Some(a) = angebot(p, &summe) {
                p.aendern("Übergabe aus dem Lesepult übergehen", |pr| {
                    pr.lesepult_uebergehen(&a.uebergabe)
                })?;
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
            let erneut = p.aendern("Frage aus dem Lesepult beantworten", |pr| {
                pr.lesepult_antworten(frage, &antwort)
            })?;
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
            let e = p.aendern(&format!("Lesepult-Projekt entfernen ({titel})"), |pr| {
                pr.lesepult_entfernen(&herkunft)
            })?;
            p.neu_laden_mit_stellen()?;
            return Ok(Some(format!(
                "„{titel}“ entfernt: {}. Strg+Z holt es zurück.",
                anzahl(e.fundstellen, "Fundstelle", "Fundstellen")
            )));
        }
        Nachricht::AusleihenNach(quelle, Some(ziel)) => {
            let ziel = als_lesepult(ziel);
            let a = p.aendern("Quelle ans Lesepult ausleihen", |pr| {
                pr.quelle_ausleihen(quelle, &ziel)
            })?;
            p.lesepult_laden().map_err(kern)?;
            return Ok(Some(format!(
                "„{}“ mit {} liegt unter {}. Im Lesepult öffnen, Abkürzungen klären und wieder übergeben. Hier bleibt alles, wie es ist.",
                a.titel,
                anzahl(a.fundstellen, "Fundstelle", "Fundstellen"),
                ziel.display()
            )));
        }
        Nachricht::RueckgabeSchliessen => p.lesepult.rueckgabe = None,
        Nachricht::Zuruecknehmen => {
            let Some((u, _)) = &p.lesepult.rueckgabe else {
                return Ok(None);
            };
            let u = u.clone();
            p.projekt
                .lesepult_sichern(u.herkunft())
                .map_err(|e| format!("Keine Sicherung möglich, deshalb nichts übernommen: {e}"))?;
            let r = p.aendern(&format!("Geklärtes übernehmen ({})", u.titel()), |pr| {
                pr.ausleihe_zuruecknehmen(&u)
            })?;
            p.neu_laden_mit_stellen()?;
            let n: usize = r.aenderungen.iter().map(|a| a.anzahl).sum();
            return Ok(Some(format!(
                "„{}“: {} übernommen. Strg+Z nimmt es zurück.",
                r.titel,
                anzahl(n, "geklärte Angabe", "geklärte Angaben")
            )));
        }
        _ => {}
    }
    Ok(None)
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
            "Gemerkt. Die Einträge kommen mit der nächsten Übergabe aus dem Lesepult; oder über „Datei › Aus Lesepult einlesen …“ die Datei noch einmal wählen."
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
        "offen im Lesepult"
    } else {
        "aus Lesepult"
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
                klein(format!(
                    "{} · zuletzt {}",
                    anzahl(x.fundstellen, "Fundstelle", "Fundstellen"),
                    crate::ki::zeit(&x.eingelesen)
                )),
                checkbox(x.automatisch)
                    .label("Änderungen von selbst übernehmen")
                    .on_toggle(move |an| {
                        Message::Lesepult(Nachricht::Schalter(herkunft.clone(), an))
                    })
                    .font(stil::SANS)
                    .text_size(14)
                    .size(16)
                    .style(stil::kaestchen),
                button(text("Wieder entfernen …").size(13).font(stil::SANS))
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
        projekte = projekte.push(klein("Noch nichts eingelesen."));
    }
    container(column![
        container(crate::namen::umschalter(p)).padding(12),
        ui::linie(),
        scrollable(projekte.padding([14, 14])).height(Length::Fill),
        ui::linie(),
        container(knopf("Datei einlesen …", false, Nachricht::Waehlen)).padding(12),
    ])
    .width(300)
    .height(Length::Fill)
    .style(stil::grund_hell)
    .into()
}

fn angebot_karte<'a>(a: &'a Angebot) -> Element<'a, Message> {
    let u = &a.uebergabe;
    let summe = || u.pruefsumme.clone();
    let (erklaerung, knoepfe) = match a.lage {
        Lage::Neu { .. } => (
            "Noch nie hier eingelesen. Die Vorschau zeigt, was hineinkommt und wohin.",
            row![knopf("Ansehen …", true, Nachricht::Ansehen(summe()))],
        ),
        Lage::NichtNeuer => (
            "Diese Datei ist älter als das schon Eingelesene, oder sie kommt von einem anderen Rechner mit anderem Stand. Beim Übernehmen kann Neueres wieder auf den älteren Stand kommen.",
            row![
                knopf("So lassen", true, Nachricht::Uebergehen(summe())),
                knopf(
                    "Trotzdem übernehmen",
                    false,
                    Nachricht::Uebernehmen(summe())
                ),
            ],
        ),
        Lage::Rueckgabe => (
            "Eine Quelle von hier, im Lesepult geklärt. Zurück kommen nur Namen und Berufe.",
            row![knopf("Ansehen …", true, Nachricht::Ansehen(summe()))],
        ),
        _ => (
            "Neuer als das Eingelesene.",
            row![knopf("Übernehmen", true, Nachricht::Uebernehmen(summe()))],
        ),
    };
    karte(column![
        column![
            klein(format!(
                "Übergabe {} vom {}",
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

/// Vorschau: welche Abkürzung was heißt, und was hier bleibt.
fn rueckgabe_karte(r: &Rueckgabe) -> Element<'_, Message> {
    let n: usize = r.aenderungen.iter().map(|a| a.anzahl).sum();
    let mut c = column![
        column![
            klein("Aus dem Lesepult zurück"),
            halbfett(r.titel.as_str(), 22),
            absatz(if n == 0 {
                "Es ist nichts Neues geklärt.".to_string()
            } else {
                "Häuser, Fundstellen, Daten und Zusammenführungen bleiben, wie sie sind. Die Schreibweise der Quelle steht weiter an jeder Nennung.".into()
            }),
        ]
        .spacing(3)
    ];
    let mut liste = column![].spacing(6);
    for a in r.aenderungen.iter().take(ZEILEN_MAX) {
        let bei = if a.feld == "Beruf" {
            anzahl(a.anzahl, "Nennung", "Nennungen")
        } else {
            anzahl(a.anzahl, "Person", "Personen")
        };
        liste = liste.push(
            row![
                klein(a.feld).size(13).width(110),
                t(if a.alt.is_empty() {
                    "(leer)"
                } else {
                    a.alt.as_str()
                })
                .width(Length::FillPortion(2)),
                halbfett(a.neu.as_str(), 14).width(Length::FillPortion(2)),
                klein(bei).size(13).width(Length::FillPortion(1)),
            ]
            .spacing(10),
        );
    }
    if r.aenderungen.len() > ZEILEN_MAX {
        liste = liste.push(klein(format!(
            "und {} weitere",
            r.aenderungen.len() - ZEILEN_MAX
        )));
    }
    if n > 0 {
        c = c.push(liste);
    }
    if !r.behalten.is_empty() {
        let mut b = column![t("Bleibt, wie es hier ist:")].spacing(3);
        for z in r.behalten.iter().take(ZEILEN_MAX) {
            b = b.push(klein(z.as_str()));
        }
        if r.behalten.len() > ZEILEN_MAX {
            b = b.push(klein(format!(
                "und {} weitere",
                r.behalten.len() - ZEILEN_MAX
            )));
        }
        c = c.push(b);
    }
    if r.offen > 0 {
        c = c.push(klein(format!(
            "{} im Lesepult noch offen.",
            anzahl(r.offen, "Angabe ist", "Angaben sind")
        )));
    }
    if r.unbekannt > 0 {
        c = c.push(klein(format!(
            "Im Lesepult neu und hier nicht angelegt: {}.",
            anzahl(r.unbekannt, "Person", "Personen")
        )));
    }
    karte(
        c.push(
            row![
                knopf(
                    if n == 0 { "Erledigt" } else { "Übernehmen" },
                    true,
                    Nachricht::Zuruecknehmen
                ),
                knopf("Später", false, Nachricht::RueckgabeSchliessen),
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
            button(t("Fundstelle ansehen"))
                .padding([6, 12])
                .style(stil::flach)
                .on_press(Message::FundstelleBearbeiten(id)),
        );
    }
    karte(c.push(knoepfe.wrap().vertical_spacing(8)))
}

/// Höchstens so viele Fragen auf einmal; die nächsten rücken nach.
const FRAGEN_MAX: usize = 50;

pub fn ansicht(p: &ProjektTab) -> Element<'_, Message> {
    let l = &p.lesepult;
    let mut mitte = column![].spacing(14);
    if let Some((herkunft, e)) = &l.entfernen
        && let Some(x) = l.projekte.iter().find(|x| x.herkunft == *herkunft)
    {
        let mut c = column![
            halbfett(format!("„{}“ wieder entfernen?", x.titel), 16),
            absatz(format!(
                "Alles daraus verschwindet aus {}: {}. Quellen, die nie im Lesepult waren, bleiben.",
                p.name,
                anzahl(e.fundstellen, "Fundstelle", "Fundstellen")
            )),
        ];
        if !e.geaendert.is_empty() {
            let mut liste = column![t(format!(
                "Hier von Hand geändert, geht mit verloren ({}):",
                e.geaendert.len()
            ))]
            .spacing(3);
            for g in e.geaendert.iter().take(12) {
                liste = liste.push(klein(g.as_str()));
            }
            if e.geaendert.len() > 12 {
                liste = liste.push(klein(format!("und {} weitere", e.geaendert.len() - 12)));
            }
            c = c.push(liste);
        }
        mitte = mitte.push(karte(
            c.push(
                row![
                    knopf("Entfernen", true, Nachricht::Entfernen(herkunft.clone())),
                    knopf("Abbrechen", false, Nachricht::EntfernenFragen(None)),
                ]
                .spacing(8),
            ),
        ));
    }
    if let Some((_, r)) = &l.rueckgabe {
        mitte = mitte.push(rueckgabe_karte(r));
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
                anzahl(l.fragen.len(), "Frage", "Fragen"),
                22,
            ))
            .push(absatz(
                "Bis zur Antwort bleibt alles, wie es ist. Eine Antwort gilt, bis sich die Angabe im Lesepult wieder ändert.",
            ));
        for f in l.fragen.iter().take(FRAGEN_MAX) {
            mitte = mitte.push(frage_karte(p, f));
        }
        if l.fragen.len() > FRAGEN_MAX {
            mitte = mitte.push(klein(format!(
                "{} weitere folgen danach.",
                l.fragen.len() - FRAGEN_MAX
            )));
        }
    } else if l.angebote.is_empty() && l.entfernen.is_none() && l.rueckgabe.is_none() {
        let (kopf, satz) = if l.projekte.is_empty() {
            (
                "Noch nichts aus dem Lesepult",
                "Liegt eine Übergabedatei neben der Projektdatei, erscheint sie hier. Sonst lässt sie sich unten links wählen.",
            )
        } else {
            (
                "Keine Fragen",
                "Alles aus dem Lesepult ist übernommen. Was dort noch unsicher ist, trägt hier den Vermerk „offen im Lesepult“ und wird dort geklärt.",
            )
        };
        mitte = mitte.push(halbfett(kopf, 22)).push(absatz(satz));
    }
    row![
        seitenleiste(p),
        ui::trenner(10000.0),
        scrollable(mitte.padding([20, 24]).max_width(900))
            .width(Length::Fill)
            .height(Length::Fill)
    ]
    .into()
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
        (Some(a), None) => format!("ab {a}"),
        (None, Some(b)) => format!("bis {b}"),
        _ => "ohne Jahr".into(),
    };
    let mut baende = column![
        halbfett("Bände", 16),
        klein("Jeder Band wird hier eine Quelle.")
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
                        anzahl(b.eintraege, "Eintrag", "Einträge")
                    ))
                ]
                .width(Length::FillPortion(2)),
                container(wahl_feld(
                    "Neue Quelle anlegen",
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
                text(format!(
                    "„{}“ hat schon {} von hier. Sind es dieselben Einträge, stehen ihre Angaben danach doppelt da. Ersetzt wird nichts.",
                    q.titel,
                    anzahl(q.fundstellen as usize, "Fundstelle", "Fundstellen")
                ))
                .size(13)
                .font(stil::SANS)
                .style(stil::bernstein),
            );
        }
    }
    let mut zaehlungen = column![
        halbfett("Zählungen der Hausnummern", 16),
        klein("Dieselbe Nummer kann in zwei Zählungen verschiedene Häuser meinen.")
    ]
    .spacing(8);
    for z in &v.zaehlungen {
        let name = z.name.clone();
        zaehlungen = zaehlungen.push(ui::linie()).push(
            row![
                t(z.name.as_str()).width(Length::FillPortion(2)),
                container(wahl_feld(
                    "Neu anlegen",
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
        klein("Aus Lesepult einlesen"),
        halbfett(format!("„{}“ nach „{}“", v.titel, p.name), 24),
    ]
    .spacing(4);
    if e.ohne_ziel {
        kopf = kopf.push(
            text(format!(
                "Die Datei sagt nicht, für welches Dorf sie bestimmt ist. Bitte prüfen, ob „{}“ stimmt. Spätere Änderungen fragen deshalb jedes Mal nach.",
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
            zahl(v.eintraege, "Einträge"),
            zahl(v.nennungen, "Nennungen"),
            zahl(v.haus_vermutet, "Häuser erschlossen"),
            zahl(v.offen, "noch offen im Lesepult"),
        ]
        .spacing(36),
        absatz("Vorhandene Quellen, Personen und die Besitzerfolge der Häuser ändern sich nicht. Was hier schon steht, wird mit niemandem von selbst verbunden, außer du hast es im Lesepult so entschieden."),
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
                .label("Spätere Änderungen von selbst übernehmen, solange das Projekt offen ist")
                .on_toggle(|an| Message::Lesepult(Nachricht::Automatisch(an)))
                .font(stil::SANS)
                .text_size(14)
                .size(16)
                .style(stil::kaestchen),
        )
        .push(klein(
            "Vorher entsteht eine Kopie der Projektdatei im selben Ordner.",
        ))
        .push(
            row![
                knopf("Einlesen", true, Nachricht::Einlesen),
                knopf("Abbrechen", false, Nachricht::Abbrechen),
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
    if s.is_empty() { "ohne Namen".into() } else { s }
}

/// Abschnitt im Haus: wer dort laut den Kirchenbüchern genannt ist. `None` ohne Einträge.
pub fn genannt<'a>(h: &'a HausAnsicht, gewaehlt: Option<i64>) -> Option<Element<'a, Message>> {
    let mut eintraege: Vec<(&FundstelleDetail, &str)> = h
        .quellen
        .iter()
        .flat_map(|q| {
            q.fundstellen
                .iter()
                .map(|f| (f, q.als.as_deref().unwrap_or_default()))
        })
        .filter(|(f, _)| f.lesepult.is_some())
        .collect();
    if eintraege.is_empty() {
        return None;
    }
    let jahr = |f: &FundstelleDetail| f.nennungen.iter().find_map(|n| n.jahr);
    eintraege.sort_by_key(|(f, _)| jahr(f).unwrap_or(i32::MAX));
    let mut c = column![
        row![
            halbfett("Genannt in Kirchenbüchern", 17),
            klein("Wer hier wohnte oder genannt ist, muss das Haus nicht besessen haben")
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
            let wohnt = n.lesepult.as_ref().is_none_or(|x| x.wohnt);
            let mut zusatz: Vec<String> = Vec::new();
            if n.rolle != l.art {
                zusatz.push(n.rolle.clone());
            }
            zusatz.extend(n.beruf.clone());
            if !wohnt {
                zusatz.push("wohnt nicht hier".into());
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
                Some(g) => format!("Haus erschlossen: {g}"),
                None => "Haus erschlossen, steht nicht im Eintrag".into(),
            }));
        }
        if !als.is_empty() {
            rechts = rechts.push(klein(format!("als {als}")));
        }
        c = c.push(ui::linie()).push(
            row![
                halbfett(
                    jahr(f).map_or_else(|| "–".to_string(), |j| j.to_string()),
                    14
                )
                .width(48),
                t(l.art.as_str()).width(92),
                rechts.width(Length::Fill),
                marke(f.status_pruefen),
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
    let mut zeile = |titel: &'static str, wert: String| {
        let alt = std::mem::replace(&mut c, column![]);
        c = alt.push(
            row![
                klein(titel).width(96),
                text(wert).size(13).font(stil::SANS).width(Length::Fill)
            ]
            .spacing(8),
        );
    };
    let da = f.nennungen.iter().filter(|n| n.person_id == person);
    for n in da {
        let Some(l) = &n.lesepult else { continue };
        zeile(
            "Genannt als",
            l.rolle.clone().unwrap_or_else(|| n.rolle.clone()),
        );
        if let Some(d) = &n.datum_text {
            zeile("Datum", d.clone());
        }
        if let Some(o) = &n.name_original {
            zeile("Geschrieben", o.clone());
        }
        if let Some(s) = &l.stand {
            zeile("Stand", s.clone());
        }
        if let Some(o) = &l.herkunftsort {
            zeile("Aus", o.clone());
        }
        if let Some(e) = &l.erschlossen {
            zeile("Erschlossen", e.clone());
        }
    }
    if let Some(l) = &f.lesepult
        && l.haus_vermutet
    {
        zeile(
            "Haus",
            l.haus_grund
                .clone()
                .map_or_else(|| "erschlossen".into(), |g| format!("erschlossen: {g}")),
        );
    }
    let andere: Vec<String> = f
        .nennungen
        .iter()
        .filter(|n| n.person_id != person)
        .map(|n| format!("{} ({})", name(n), n.rolle))
        .collect();
    if !andere.is_empty() {
        zeile("Mit genannt", andere.join(", "));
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
        klein("Der Wortlaut steht im Lesepult, dort nach Band, Seite und Zeile."),
    ]
    .spacing(6)
    .into()
}
