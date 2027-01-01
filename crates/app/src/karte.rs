//! Workspace Karte: Plan importieren (SVG oder Bild), Abgleich, Kartenansicht mit Zoom, Hover,
//! Klick und Handkorrektur; fehlende Häuser per Klick setzen.
//!
//! Die Ansicht (Zoom, Mitte, Fläche unter der Maus) liegt im Zustand des Projekts, nicht im
//! Canvas. So lässt sich alles mit Nachrichten testen und fotografieren; der Canvas merkt sich
//! nur, ob gerade gezogen wird.

use std::path::{Path, PathBuf};

use iced::widget::canvas::{self, Frame, Geometry, Stroke};
use iced::widget::{
    Space, button, column, container, pick_list, row, scrollable, text, text_input,
};
use iced::{
    Alignment, Color, Element, Length, Point, Rectangle, Renderer, Size, Task, Theme, mouse,
};
use kern::{FlaechenArt, PlanAnsicht, PlanFlaeche, PlanImport, ZeichnungArt};

use crate::anordnung::{Bereich, Breite, Teil};
use crate::app::{App, Message, ProjektTab, Workspace};
use crate::shell;
use crate::stil;
use crate::ui::{self, halbfett, klein, pfad, symbol, t};
use crate::zeichnen::{self, Ebene, Zustand as Bearbeiten};

/// Zoomgrenzen relativ zu „Ganz zeigen“.
const ZOOM_MIN: f32 = 0.5;
const ZOOM_MAX: f32 = 40.0;
/// Zoomstufe für „Auf der Karte zeigen“.
const ZOOM_HAUS: f32 = 5.0;
/// Ab diesem Radius auf dem Schirm steht die Nummer neben einem Punkt.
const PUNKT_LESBAR: f32 = 5.0;
/// Kleinste Schrift der Hausnummern in einer Fläche.
const NUMMER_MIN: f32 = 7.5;

/// Schriftgröße einer Hausnummer beim Maßstab `s`. Auf einer kleinen Karte (etwa neben einem
/// Haus) bleibt sie bei [`NUMMER_MIN`], solange sie in ihre Fläche passt; sonst `None`.
fn nummer_groesse(s: f32, zeichen: usize, flaeche: Size) -> Option<f32> {
    let schrift = (s * 11.0).min(14.0);
    if schrift >= NUMMER_MIN {
        return Some(schrift);
    }
    let passt = zeichen as f32 * NUMMER_MIN * 0.6 <= flaeche.width - 2.0
        && NUMMER_MIN * 1.3 <= flaeche.height - 2.0;
    passt.then_some(NUMMER_MIN)
}
/// Rand beim Einpassen des Plans.
const EINPASSEN: f64 = 0.96;

/// Ausschnitt der Karte: Zoom relativ zu „ganz“ und die Plankoordinate in der Mitte.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KartenSicht {
    pub zoom: f32,
    /// `None` = Mitte des Plans
    pub mitte: Option<[f64; 2]>,
}

impl Default for KartenSicht {
    fn default() -> Self {
        KartenSicht {
            zoom: 1.0,
            mitte: None,
        }
    }
}

/// Umrechnung zwischen Plan und Bildschirm für eine Canvasgröße.
#[derive(Debug, Clone, Copy)]
pub struct Abbildung {
    /// Bildpunkte je Planeinheit
    pub massstab: f64,
    pub mitte: [f64; 2],
    pub groesse: Size,
}

impl Abbildung {
    pub fn neu(rahmen: [f64; 4], sicht: KartenSicht, groesse: Size) -> Abbildung {
        let [x, y, b, h] = rahmen;
        let passend = (f64::from(groesse.width) / b.max(1e-9))
            .min(f64::from(groesse.height) / h.max(1e-9))
            * EINPASSEN;
        Abbildung {
            massstab: passend * f64::from(sicht.zoom),
            mitte: sicht.mitte.unwrap_or([x + b / 2.0, y + h / 2.0]),
            groesse,
        }
    }

    pub fn zu_schirm(&self, p: [f64; 2]) -> Point {
        Point::new(
            (f64::from(self.groesse.width) / 2.0 + (p[0] - self.mitte[0]) * self.massstab) as f32,
            (f64::from(self.groesse.height) / 2.0 + (p[1] - self.mitte[1]) * self.massstab) as f32,
        )
    }

    pub fn zu_plan(&self, p: Point) -> [f64; 2] {
        [
            self.mitte[0] + (f64::from(p.x) - f64::from(self.groesse.width) / 2.0) / self.massstab,
            self.mitte[1] + (f64::from(p.y) - f64::from(self.groesse.height) / 2.0) / self.massstab,
        ]
    }
}

/// Was unter dem neuen Plan liegt.
pub enum Grundlage {
    Svg(String),
    /// PNG oder JPG
    Bild(Vec<u8>),
}

impl Grundlage {
    fn groesse(&self) -> usize {
        match self {
            Grundlage::Svg(s) => s.len(),
            Grundlage::Bild(b) => b.len(),
        }
    }
}

/// Laufender Import einer Karte.
pub struct KartenImport {
    pub pfad: PathBuf,
    pub grundlage: Grundlage,
    pub name: String,
    pub zaehlung: Option<i64>,
    pub jahr: String,
    pub herkunft: String,
    /// Abgleich nach dem Import
    pub ergebnis: Option<PlanImport>,
}

/// Kennung des Kartenbereichs (für Tests und Fotos).
pub fn kartenflaeche() -> iced::widget::Id {
    iced::widget::Id::new("karte")
}

// ---------- Nachrichten ----------

fn dialog() -> Task<Message> {
    Task::perform(
        async {
            rfd::AsyncFileDialog::new()
                .set_title(tr!("Karte importieren", "Import map"))
                .add_filter(
                    tr!("Plan (SVG, PNG, JPG)", "Plan (SVG, PNG, JPG)"),
                    &["svg", "png", "jpg", "jpeg"],
                )
                .pick_file()
                .await
                .map(|h| h.path().to_path_buf())
        },
        Message::KarteGewaehlt,
    )
}

pub(crate) fn jahr(wert: &str) -> Result<Option<i32>, String> {
    let wert = wert.trim();
    if wert.is_empty() {
        return Ok(None);
    }
    wert.parse().map(Some).map_err(|_| {
        trf!(
            "„{wert}“ ist kein Jahr. Bitte eine Zahl wie 1833 eingeben.",
            "“{wert}” is not a year. Please enter a number such as 1833."
        )
    })
}

fn starten(p: &mut ProjektTab, pfad: &Path) -> Result<(), String> {
    let grundlage = if kern::karte::ist_bild(pfad) {
        std::fs::read(pfad).map(Grundlage::Bild)
    } else {
        std::fs::read_to_string(pfad).map(Grundlage::Svg)
    }
    .map_err(|e| {
        trf!(
            "{} lässt sich nicht lesen: {e}",
            "{} cannot be read: {e}",
            pfad.display()
        )
    })?;
    p.erfassung = None;
    p.tabellen_import = None;
    p.zaehlungen_offen = false;
    p.karte_setzen = None;
    p.workspace = Workspace::Karte;
    p.karten_import = Some(KartenImport {
        pfad: pfad.to_path_buf(),
        grundlage,
        name: pfad
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
        zaehlung: p.zaehlung,
        jahr: String::new(),
        herkunft: String::new(),
        ergebnis: None,
    });
    Ok(())
}

fn plan_speichern(p: &mut ProjektTab, imp: &KartenImport) -> Result<PlanImport, String> {
    let zaehlung = imp.zaehlung.ok_or(tr!(
        "Bitte die Zählung wählen, in der die Hausnummern des Plans gelten.",
        "Please choose the numbering that the house numbers on the plan belong to."
    ))?;
    let plan = kern::NeuerPlan {
        name: imp.name.clone(),
        zaehlung_id: zaehlung,
        jahr: jahr(&imp.jahr)?,
        herkunft: Some(imp.herkunft.clone()),
        ..Default::default()
    };
    p.aendern(tr!("Karte importieren", "Import map"), |pr| {
        match &imp.grundlage {
            Grundlage::Svg(svg) => pr.plan_importieren_svg(&plan, svg),
            Grundlage::Bild(bild) => pr.plan_importieren_bild(&plan, bild),
        }
    })
}

/// Setzt die gewählte Nummer an diese Stelle; danach ist die nächste fehlende an der Reihe.
fn setzen(p: &mut ProjektTab, [x, y]: [f64; 2]) -> Result<(), String> {
    let (Some(plan), Some(nr)) = (p.plan_id, p.karte_setzen.clone()) else {
        return Ok(());
    };
    let fehlt = p.fehlt_auf_der_karte();
    let stelle = fehlt.iter().position(|n| *n == nr).unwrap_or(0);
    let naechste = fehlt
        .iter()
        .cycle()
        .skip(stelle + 1)
        .take(fehlt.len().saturating_sub(1))
        .next()
        .cloned();
    p.aendern(
        tr!("Haus auf die Karte setzen", "Place house on the map"),
        |pr| pr.haus_setzen(plan, &nr, x, y),
    )?;
    p.karte_setzen = naechste;
    p.neu_laden().map_err(|e| e.to_string())
}

fn wegnehmen(p: &mut ProjektTab) -> Result<(), String> {
    let Some(f) = p.karte_auswahl else {
        return Ok(());
    };
    p.aendern(
        tr!("Haus von der Karte nehmen", "Remove house from the map"),
        |pr| pr.von_karte_nehmen(f),
    )?;
    p.karte_auswahl = None;
    p.neu_laden().map_err(|e| e.to_string())
}

fn importieren(p: &mut ProjektTab) -> Result<String, String> {
    // für die Dauer der Änderung herausnehmen: ein Scan soll nicht kopiert werden
    let imp = p
        .karten_import
        .take()
        .ok_or(tr!("Kein Import offen.", "No import open."))?;
    let ergebnis = plan_speichern(p, &imp);
    let bild = matches!(imp.grundlage, Grundlage::Bild(_));
    if !bild || ergebnis.is_err() {
        p.karten_import = Some(imp);
    }
    let e = ergebnis?;
    p.plan_bild = None;
    let text = if bild {
        tr!("Bild importiert. Rechts eine Hausnummer wählen und auf ihr Haus klicken. Strg+Z nimmt den Import zurück.", "Image imported. Choose a house number on the right and click its house. Ctrl+Z undoes the import.").into()
    } else {
        trf!(
            "Karte importiert: {} von {} Hausnummern passen. Strg+Z nimmt den Import zurück.",
            "Map imported: {} of {} house numbers match. Ctrl+Z undoes the import.",
            e.zugeordnet,
            e.nummern
        )
    };
    p.plan_id = Some(e.plan_id);
    p.karten_sicht = KartenSicht::default();
    if let Some(imp) = p.karten_import.as_mut() {
        imp.ergebnis = Some(e);
    }
    p.neu_laden().map_err(|e| e.to_string())?;
    Ok(text)
}

/// Verarbeitet alle Nachrichten der Karte.
pub fn update(app: &mut App, m: Message) -> Task<Message> {
    if let Message::KarteImportieren = m {
        if app.projekt().is_none() {
            app.melden(
                tr!(
                    "Bitte zuerst ein Projekt öffnen oder anlegen.",
                    "Please open or create a project first."
                ),
                true,
            );
            return Task::none();
        }
        return dialog();
    }
    let Some(p) = app.projekt_mut() else {
        return Task::none();
    };
    let mut meldung: Option<(String, bool)> = None;
    let mut haus: Option<String> = None;
    match m {
        Message::KarteGewaehlt(Some(pfad)) => {
            if let Err(e) = starten(p, &pfad) {
                meldung = Some((e, true));
            }
        }
        Message::KarteImpName(n) => {
            if let Some(i) = p.karten_import.as_mut() {
                i.name = n;
            }
        }
        Message::KarteImpJahr(j) => {
            if let Some(i) = p.karten_import.as_mut() {
                i.jahr = j;
            }
        }
        Message::KarteImpHerkunft(h) => {
            if let Some(i) = p.karten_import.as_mut() {
                i.herkunft = h;
            }
        }
        Message::KarteImpZaehlung(z) => {
            if let Some(i) = p.karten_import.as_mut() {
                i.zaehlung = Some(z);
            }
        }
        Message::KarteImpImportieren => {
            meldung = Some(match importieren(p) {
                Ok(text) => (text, false),
                Err(e) => (e, true),
            });
        }
        Message::KarteImpAbbrechen => p.karten_import = None,
        Message::KarteImpFertig => {
            p.karten_import = None;
            p.workspace = Workspace::Karte;
        }
        Message::PlanWaehlen(id) => {
            p.plan_id = Some(id);
            p.karten_sicht = KartenSicht::default();
            p.karte_haus = false;
            p.karte_schwebe = None;
            p.karte_auswahl = None;
            p.karte_setzen = None;
            if let Err(e) = p.neu_laden() {
                meldung = Some((e.to_string(), true));
            }
        }
        Message::KarteZoom { faktor, um } => {
            let s = &mut p.karten_sicht;
            let neu = (s.zoom * faktor).clamp(ZOOM_MIN, ZOOM_MAX);
            let wirklich = f64::from(neu / s.zoom);
            if let (Some(u), Some(plan)) = (um, p.plan.as_ref()) {
                let [x, y, b, h] = plan.rahmen;
                let [mx, my] = s.mitte.unwrap_or([x + b / 2.0, y + h / 2.0]);
                s.mitte = Some([u[0] + (mx - u[0]) / wirklich, u[1] + (my - u[1]) / wirklich]);
            }
            s.zoom = neu;
        }
        Message::KarteVerschieben([dx, dy]) => {
            if let Some(plan) = p.plan.as_ref() {
                let [x, y, b, h] = plan.rahmen;
                let [mx, my] = p.karten_sicht.mitte.unwrap_or([x + b / 2.0, y + h / 2.0]);
                p.karten_sicht.mitte = Some([mx + dx, my + dy]);
            }
        }
        Message::KarteGanz => p.karten_sicht = KartenSicht::default(),
        Message::KarteSchweben(f) => p.karte_schwebe = f,
        Message::KarteKlick(id) => {
            let flaeche = p.plan.as_ref().and_then(|a| {
                a.flaeche(id)
                    .map(|f| (a.plan.zaehlung_id, f.nr.clone(), f.beschriftung.clone()))
            });
            match flaeche {
                Some((_, Some(nr), _)) => haus = Some(nr),
                Some((_, None, beschriftung)) => {
                    p.karte_haus = false;
                    p.karte_auswahl = Some(id);
                    // eine Nummer aus dem Plan steht schon im Feld
                    p.karte_nummer = beschriftung
                        .as_deref()
                        .and_then(kern::hausnummer::normalisieren)
                        .unwrap_or_default();
                }
                None => {}
            }
        }
        Message::KarteGrundstueck(id) => {
            haus = p
                .plan
                .as_ref()
                .and_then(|a| a.zeichnung(id))
                .and_then(|z| z.haeuser.first().map(|h| h.1.clone()));
        }
        Message::KarteHaus(nr) => {
            let mitte = p.plan.as_ref().and_then(|a| {
                let f = a.flaechen.iter().find(|f| f.nr.as_ref() == Some(&nr))?;
                Some(f.mitte())
            });
            if mitte.is_some() && p.karten_sicht.zoom > 1.0 {
                p.karten_sicht.mitte = mitte;
            }
            haus = Some(nr);
        }
        Message::KarteStelle(mitte) => {
            p.karten_sicht = KartenSicht {
                zoom: ZOOM_HAUS,
                mitte: Some(mitte),
            };
        }
        Message::KarteHausZu => {
            p.karte_haus = false;
            p.auswahl = None;
        }
        Message::KarteHausGross => p.workspace = Workspace::Haeuser,
        Message::KarteZeigen(id) => match zeigen(p, id) {
            Ok(()) => {}
            Err(e) => meldung = Some((e, true)),
        },
        Message::KarteSetzen(nr) => {
            p.karte_auswahl = None;
            p.karte_haus = false;
            p.karte_setzen = Some(nr);
        }
        Message::KarteSetzenBei(stelle) => {
            if let Err(e) = setzen(p, stelle) {
                meldung = Some((e, true));
            }
        }
        Message::KarteSetzenEnde => p.karte_setzen = None,
        Message::KarteAnwaehlen(id) => match zeigen(p, id) {
            Ok(()) => {
                p.karte_schwebe = None;
                p.karte_haus = false;
                p.karte_auswahl = Some(id);
            }
            Err(e) => meldung = Some((e, true)),
        },
        Message::KarteWegnehmen => {
            if let Err(e) = wegnehmen(p) {
                meldung = Some((e, true));
            }
        }
        Message::KarteNummer(n) => p.karte_nummer = n,
        Message::KarteAuswahlWeg => {
            p.karte_auswahl = None;
            p.karte_nummer.clear();
        }
        Message::KarteZuordnen => {
            if let Some(f) = p.karte_auswahl {
                let nr = p.karte_nummer.clone();
                match p.aendern(tr!("Fläche zuordnen", "Assign area"), |pr| {
                    pr.flaeche_zuordnen_nummer(f, &nr)
                }) {
                    Ok(_) => {
                        p.karte_auswahl = None;
                        p.karte_nummer.clear();
                        meldung = Some(match p.neu_laden() {
                            Ok(()) => (
                                trf!(
                                    "Fläche mit Haus {} verknüpft.",
                                    "Area linked to house {}.",
                                    nr.trim()
                                ),
                                false,
                            ),
                            Err(e) => (e.to_string(), true),
                        });
                    }
                    Err(e) => meldung = Some((e, true)),
                }
            }
        }
        _ => {}
    }
    if let Some(nr) = haus
        && let Err(e) = haus_daneben(p, &nr)
    {
        meldung = Some((e, true));
    }
    if let Some((text, fehler)) = meldung {
        app.melden(text, fehler);
    }
    Task::none()
}

/// Zeigt ein Haus aus der Zählung des Plans neben der Karte.
fn haus_daneben(p: &mut ProjektTab, nr: &str) -> Result<(), String> {
    let Some(z) = p.plan.as_ref().map(|a| a.plan.zaehlung_id) else {
        return Ok(());
    };
    let h = p
        .projekt
        .haus_ansicht_in(z, nr)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| {
            trf!(
                "Ein Haus „{nr}“ gibt es in diesem Projekt nicht.",
                "There is no house “{nr}” in this project."
            )
        })?;
    p.haus = Some(h);
    p.auswahl = None;
    p.karte_auswahl = None;
    p.karte_haus = true;
    // „Groß öffnen“ und „Alle Häuser“ bleiben dann in dieser Zählung
    if p.zaehlung != Some(z) {
        p.zaehlung = Some(z);
        p.neu_laden().map_err(|e| e.to_string())?;
    }
    Ok(())
}

impl ProjektTab {
    /// Das Haus, das gerade neben der Karte steht; beim Bearbeiten, Setzen und Zuordnen keines.
    pub fn haus_neben_der_karte(&self) -> Option<&kern::HausAnsicht> {
        let frei = self.workspace == Workspace::Karte
            && self.karte_haus
            && !self.zeichnen.offen
            && self.karte_setzen.is_none()
            && self.karte_auswahl.is_none();
        self.haus.as_ref().filter(|_| frei)
    }

    /// Die Grundstücke eines Hauses im offenen Plan: Angaben, und mit welchen Häusern es sie
    /// teilt.
    pub(crate) fn grundstuecke(&self, h: &kern::HausAnsicht) -> Vec<(String, Vec<&str>)> {
        let Some(a) = &self.plan else {
            return Vec::new();
        };
        a.zeichnungen
            .iter()
            .filter(|z| {
                z.haeuser.iter().any(|x| x.0 == h.haus_id) && self.zeichnen.zeigt_zeichnung(z)
            })
            .filter_map(|z| {
                let andere: Vec<&str> = z
                    .haeuser
                    .iter()
                    .filter(|x| x.0 != h.haus_id)
                    .map(|x| x.1.as_str())
                    .collect();
                let mut teile: Vec<String> = z.name.iter().cloned().collect();
                teile.extend(match (z.von, z.bis) {
                    (Some(v), Some(b)) => Some(format!("{v}–{b}")),
                    (Some(v), None) => Some(trf!("seit {v}", "since {v}")),
                    (None, Some(b)) => Some(trf!("bis {b}", "until {b}")),
                    (None, None) => None,
                });
                if !andere.is_empty() {
                    teile.push(tr!("gemeinsam mit", "shared with").into());
                }
                (!teile.is_empty()).then(|| {
                    let angaben = trf!("Grundstück: {}", "Plot: {}", teile.join(" · "));
                    (angaben, andere)
                })
            })
            .collect()
    }
}

/// Öffnet ein Haus dieser Zählung im Bereich Häuser.
pub(crate) fn haus_zeigen(app: &mut App, zaehlung: i64, nr: &str) {
    if let Some(p) = app.projekt_mut() {
        p.zaehlung = Some(zaehlung);
        p.zaehlungen_offen = false;
        p.workspace = Workspace::Haeuser;
        if let Err(e) = p.neu_laden() {
            app.melden(e.to_string(), true);
        }
    }
    app.haus_oeffnen(nr);
}

/// Öffnet die Karte mit dieser Fläche in der Mitte, vergrößert und hervorgehoben.
fn zeigen(p: &mut ProjektTab, flaeche: i64) -> Result<(), String> {
    let plan_id = match p.plan.as_ref() {
        Some(a) if a.flaeche(flaeche).is_some() => a.plan.id,
        _ => p
            .plaene
            .iter()
            .map(|x| x.id)
            .find(|id| {
                p.projekt
                    .plan_ansicht(*id)
                    .ok()
                    .flatten()
                    .is_some_and(|a| a.flaeche(flaeche).is_some())
            })
            .ok_or(tr!(
                "Diese Fläche gibt es in keinem Plan mehr.",
                "This area is no longer on any plan."
            ))?,
    };
    if p.plan_id != Some(plan_id) {
        p.plan_id = Some(plan_id);
        p.neu_laden().map_err(|e| e.to_string())?;
    }
    let mitte = p
        .plan
        .as_ref()
        .and_then(|a| a.flaeche(flaeche))
        .map(PlanFlaeche::mitte);
    p.workspace = Workspace::Karte;
    p.karten_sicht = KartenSicht {
        zoom: ZOOM_HAUS,
        mitte,
    };
    // vom Haus aus gekommen: Es bleibt neben der Karte stehen
    p.karte_haus = p.haus.as_ref().is_some_and(|h| {
        p.plan.as_ref().is_some_and(|a| {
            a.plan.zaehlung_id == h.zaehlung_id
                && a.flaeche(flaeche).and_then(|f| f.nr.as_ref()) == Some(&h.nr)
        })
    });
    p.auswahl = None;
    p.karte_schwebe = Some(flaeche);
    p.zeichnen.offen = false;
    p.karte_auswahl = None;
    p.karte_setzen = None;
    Ok(())
}

// ---------- Zustand einer Fläche ----------

/// Wie eine Fläche gezeichnet wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zustand {
    /// Haus mit Fundstellen
    Belegt,
    /// mindestens eine Fundstelle zu prüfen
    Pruefen,
    /// mit einem Haus verknüpft, das keine Fundstelle hat
    OhneFundstelle,
    /// Haus im Plan ohne Haus im Projekt
    OhneZuordnung,
    /// Wasser und Straßen
    Grundriss,
    /// Gebäude ohne Hausnummer und Sonstiges
    Sonstiges,
}

pub fn zustand(f: &PlanFlaeche) -> Zustand {
    if f.art.ist_grundriss() {
        return Zustand::Grundriss;
    }
    match (f.haus_id, f.art) {
        (Some(_), _) if f.pruefen => Zustand::Pruefen,
        (Some(_), _) if f.fundstellen > 0 => Zustand::Belegt,
        (Some(_), _) => Zustand::OhneFundstelle,
        (None, FlaechenArt::Haus | FlaechenArt::Punkt) => Zustand::OhneZuordnung,
        (None, _) => Zustand::Sonstiges,
    }
}

/// Füllung und Rand je Zustand, wie die Kacheln in „Häuser“.
fn farben(z: Zustand, art: FlaechenArt) -> (Color, Option<Color>) {
    match z {
        Zustand::Belegt => (stil::FLAECHE, Some(stil::TEXT2)),
        Zustand::Pruefen => (stil::BERNSTEIN_GRUND, Some(stil::BERNSTEIN_PUNKT)),
        Zustand::OhneFundstelle => (stil::GRUND_HELL, Some(stil::RAND)),
        Zustand::OhneZuordnung => (
            Color {
                a: 0.55,
                ..stil::GRUND_HELL
            },
            Some(stil::RAND),
        ),
        Zustand::Grundriss if art == FlaechenArt::Wasser => (stil::WASSER, None),
        Zustand::Grundriss => (zeichnen::bild::STRASSE, Some(zeichnen::bild::STRASSE_RAND)),
        Zustand::Sonstiges => (stil::LINIE, Some(stil::RAND)),
    }
}

// ---------- Canvas ----------

struct Kartenbild<'a> {
    /// Wo eine KI gerade arbeitet
    ki: Option<&'a crate::taetigkeit::Gezeigt>,
    plan: &'a PlanAnsicht,
    sicht: KartenSicht,
    schwebe: Option<i64>,
    auswahl: Option<i64>,
    /// Der nächste Klick setzt ein Haus, statt eines zu öffnen.
    setzen: bool,
    /// Nummer des Hauses, das neben der Karte steht.
    daneben: Option<&'a str>,
    bearbeiten: &'a Bearbeiten,
}

/// Der Scan unter dem Plan. Er braucht eine eigene Ebene: Innerhalb eines Canvas liegen Bilder
/// immer über den Flächen.
struct Scan<'a> {
    bild: &'a iced::widget::image::Handle,
    rahmen: [f64; 4],
    sicht: KartenSicht,
}

impl canvas::Program<Message> for Scan<'_> {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), stil::LEISTE);
        let a = Abbildung::neu(self.rahmen, self.sicht, bounds.size());
        let [x, y, b, h] = self.rahmen;
        let ecke = a.zu_schirm([x, y]);
        let groesse = Size::new((b * a.massstab) as f32, (h * a.massstab) as f32);
        frame.draw_image(
            Rectangle::new(ecke, groesse),
            canvas::Image::new(self.bild.clone()),
        );
        vec![frame.into_geometry()]
    }
}

#[derive(Default)]
struct Ziehen {
    /// letzte Mausposition, solange die Taste gedrückt ist
    von: Option<Point>,
    bewegt: bool,
    halten: zeichnen::bild::Halten,
}

impl Kartenbild<'_> {
    fn abbildung(&self, groesse: Size) -> Abbildung {
        Abbildung::neu(self.plan.rahmen, self.sicht, groesse)
    }

    fn treffer(&self, a: &Abbildung, p: Point) -> Option<&PlanFlaeche> {
        let [x, y] = a.zu_plan(p);
        self.plan.flaeche_bei(x, y)
    }

    /// Das Grundstück eines Hauses an dieser Stelle.
    fn grundstueck(&self, a: &Abbildung, p: Point) -> Option<i64> {
        let [x, y] = a.zu_plan(p);
        self.plan
            .zeichnungen
            .iter()
            .rev()
            .find(|z| {
                z.art == kern::ZeichnungArt::Grundstueck
                    && !z.haeuser.is_empty()
                    && self.bearbeiten.zeigt_zeichnung(z)
                    && z.enthaelt(x, y)
            })
            .map(|z| z.id)
    }
}

fn pfad(a: &Abbildung, f: &PlanFlaeche) -> canvas::Path {
    canvas::Path::new(|b| {
        for ring in &f.ringe {
            for (i, p) in ring.iter().enumerate() {
                let q = a.zu_schirm(*p);
                if i == 0 {
                    b.move_to(q);
                } else {
                    b.line_to(q);
                }
            }
            b.close();
        }
    })
}

impl canvas::Program<Message> for Kartenbild<'_> {
    type State = Ziehen;

    fn update(
        &self,
        state: &mut Ziehen,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let a = self.abbildung(bounds.size());
        let iced::Event::Mouse(m) = event else {
            return None;
        };
        let innen = cursor.position_in(bounds);
        if self.bearbeiten.offen && !self.setzen {
            let gedrueckt = state.von.map(|_| state.bewegt);
            if let Some(aktion) = zeichnen::bild::ereignis(
                &mut state.halten,
                m,
                (&a, self.plan, self.bearbeiten),
                bounds,
                cursor,
                gedrueckt,
            ) {
                if matches!(m, mouse::Event::ButtonReleased(_)) {
                    state.von = None;
                }
                return aktion;
            }
        }
        match m {
            mouse::Event::ButtonPressed(mouse::Button::Left) => {
                let p = innen?;
                state.von = Some(p);
                state.bewegt = false;
                Some(canvas::Action::capture())
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) => {
                state.von.take()?;
                if state.bewegt {
                    return Some(canvas::Action::capture());
                }
                if self.setzen {
                    let stelle = a.zu_plan(innen?);
                    return Some(
                        canvas::Action::publish(Message::KarteSetzenBei(stelle)).and_capture(),
                    );
                }
                let p = innen?;
                let nachricht = match self.treffer(&a, p) {
                    Some(f) => Message::KarteKlick(f.id),
                    None => Message::KarteGrundstueck(self.grundstueck(&a, p)?),
                };
                Some(canvas::Action::publish(nachricht).and_capture())
            }
            mouse::Event::CursorMoved { .. } => {
                if let (Some(von), Some(jetzt)) = (state.von, cursor.position_in(bounds)) {
                    let (dx, dy) = (jetzt.x - von.x, jetzt.y - von.y);
                    if dx.abs() + dy.abs() < 0.5 {
                        return None;
                    }
                    if !state.bewegt && dx.abs() + dy.abs() < 3.0 {
                        return None;
                    }
                    state.bewegt = true;
                    state.von = Some(jetzt);
                    return Some(
                        canvas::Action::publish(Message::KarteVerschieben([
                            -f64::from(dx) / a.massstab,
                            -f64::from(dy) / a.massstab,
                        ]))
                        .and_capture(),
                    );
                }
                let hier = innen.and_then(|p| self.treffer(&a, p)).map(|f| f.id);
                (hier != self.schwebe)
                    .then(|| canvas::Action::publish(Message::KarteSchweben(hier)))
            }
            mouse::Event::CursorLeft => self
                .schwebe
                .is_some()
                .then(|| canvas::Action::publish(Message::KarteSchweben(None))),
            mouse::Event::WheelScrolled { delta } => {
                let p = innen?;
                let schritte = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => *y / 40.0,
                };
                if schritte == 0.0 {
                    return None;
                }
                Some(
                    canvas::Action::publish(Message::KarteZoom {
                        faktor: 1.2_f32.powf(schritte),
                        um: Some(a.zu_plan(p)),
                    })
                    .and_capture(),
                )
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _: &Ziehen,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let a = self.abbildung(bounds.size());
        if !self.plan.bild {
            frame.fill_rectangle(Point::ORIGIN, bounds.size(), stil::LEISTE);
        }
        let s = a.massstab as f32;
        let b = self.bearbeiten;
        let sichtbar = |f: &PlanFlaeche| {
            let lo = a.zu_schirm([f.umriss[0], f.umriss[1]]);
            let hi = a.zu_schirm([f.umriss[2], f.umriss[3]]);
            b.zeigt_flaeche(f)
                && hi.x >= 0.0
                && hi.y >= 0.0
                && lo.x <= bounds.width
                && lo.y <= bounds.height
        };
        let breite = (s * 1.2).clamp(0.6, 1.2);
        // Wasser und Straßen zuunterst, darüber die Grundstücke, darüber die Häuser
        let (unten, oben): (Vec<_>, Vec<_>) = self
            .plan
            .flaechen
            .iter()
            .filter(|f| sichtbar(f))
            .partition(|f| f.art.ist_grundriss());
        for f in &unten {
            let (fuellung, rand) = farben(Zustand::Grundriss, f.art);
            let weg = pfad(&a, f);
            frame.fill(&weg, fuellung);
            if let Some(rand) = rand {
                frame.stroke(&weg, Stroke::default().with_color(rand).with_width(1.0));
            }
        }
        zeichnen::bild::zeichnungen(&mut frame, &a, self.plan, b);
        for f in oben {
            let z = zustand(f);
            let (fuellung, rand) = farben(z, f.art);
            let weg = pfad(&a, f);
            frame.fill(&weg, fuellung);
            if f.art == FlaechenArt::Punkt {
                frame.stroke(
                    &weg,
                    Stroke::default().with_color(stil::BLAU).with_width(2.0),
                );
                continue;
            }
            if let Some(rand) = rand {
                let mut strich = Stroke::default().with_color(rand).with_width(breite);
                if z == Zustand::OhneZuordnung {
                    strich.line_dash = canvas::LineDash {
                        segments: &[3.0, 2.5],
                        offset: 0,
                    };
                }
                frame.stroke(&weg, strich);
            }
        }
        for f in
            self.plan.flaechen.iter().filter(|f| {
                self.daneben.is_some() && f.nr.as_deref() == self.daneben && sichtbar(f)
            })
        {
            let weg = pfad(&a, f);
            frame.fill(&weg, stil::HELLBLAU);
            frame.stroke(
                &weg,
                Stroke::default().with_color(stil::BLAU).with_width(2.5),
            );
        }
        // Hier arbeitet gerade eine KI
        for f in self.plan.flaechen.iter().filter(|f| {
            let nr = f.nr.as_deref().unwrap_or_default();
            sichtbar(f)
                && self
                    .ki
                    .is_some_and(|k| k.ist_haus(self.plan.plan.zaehlung_id, nr))
        }) {
            let weg = pfad(&a, f);
            frame.fill(&weg, stil::VIOLETT_GRUND);
            frame.stroke(
                &weg,
                Stroke::default().with_color(stil::VIOLETT).with_width(2.5),
            );
        }
        // Hervorhebung: gewählt zum Zuordnen, darüber die Fläche unter der Maus
        for (id, fuellung, rand) in [
            (self.auswahl, stil::HELLBLAU, 2.5),
            (self.schwebe, stil::BLAU_GRUND, 2.0),
        ] {
            if let Some(f) = id.and_then(|id| self.plan.flaeche(id)) {
                let weg = pfad(&a, f);
                frame.fill(&weg, fuellung);
                frame.stroke(
                    &weg,
                    Stroke::default().with_color(stil::BLAU).with_width(rand),
                );
            }
        }
        if b.offen {
            zeichnen::bild::oben(&mut frame, &a, self.plan, b);
        }
        // Text liegt im Canvas immer über den Flächen, auch über dem Tooltip: Was dort
        // stünde, bleibt weg.
        let schwebe = self.schwebe.and_then(|id| self.plan.flaeche(id));
        let kasten = schwebe.map(|f| tooltip_kasten(&a, f, bounds.size()));
        let frei = |mitte: Point, breite: f32, hoehe: f32| {
            kasten.is_none_or(|k: Rectangle| {
                !k.intersects(&Rectangle::new(
                    Point::new(mitte.x - breite / 2.0, mitte.y - hoehe / 2.0),
                    Size::new(breite, hoehe),
                ))
            })
        };
        // Nummern am Rand würden sonst über Leisten neben der Karte stehen
        let ganz_drin = |mitte: Point, breite: f32, hoehe: f32| {
            mitte.x >= breite / 2.0
                && mitte.y >= hoehe / 2.0
                && mitte.x <= bounds.width - breite / 2.0
                && mitte.y <= bounds.height - hoehe / 2.0
        };
        // Beschriftungen des Plans (Straßen, Titel), gedreht wie im Plan
        let strassen = zeichnen::bild::strassennamen(&a, self.plan, b);
        let plan_texte = self
            .plan
            .beschriftungen
            .iter()
            .filter(|b| !strassen.iter().any(|s| s.0 == b.text))
            .cloned();
        // Der Name einer gezeichneten Straße füllt sie nicht ganz aus
        let texte =
            strassen.iter().map(
                |(name, [x, y], winkel, breite)| kern::karte::PlanBeschriftung {
                    text: name.clone(),
                    x: *x,
                    y: *y,
                    groesse: (breite * 0.7).min(18.0 / a.massstab),
                    winkel: winkel.to_degrees(),
                },
            );
        for b in plan_texte.chain(texte) {
            let groesse = b.groesse as f32 * s;
            if !(7.0..=90.0).contains(&groesse) {
                continue;
            }
            let p = a.zu_schirm([b.x, b.y]);
            let lang = b.text.chars().count() as f32 * groesse * 0.55;
            // Schrift wird nicht am Kartenrand abgeschnitten, sie stünde sonst über den Leisten
            let (sin, cos) = (b.winkel.to_radians() as f32).sin_cos();
            let quer = lang * cos.abs() + groesse * sin.abs();
            let hoch = lang * sin.abs() + groesse * cos.abs();
            if !frei(p, lang, lang) || !ganz_drin(p, quer, hoch) {
                continue;
            }
            frame.with_save(|fr| {
                fr.translate(iced::Vector::new(p.x, p.y));
                fr.rotate(b.winkel.to_radians() as f32);
                fr.fill_text(canvas::Text {
                    content: b.text.clone(),
                    position: Point::ORIGIN,
                    color: stil::GEDAEMPFT,
                    size: groesse.into(),
                    font: stil::SANS,
                    align_x: iced::widget::text::Alignment::Center,
                    align_y: iced::alignment::Vertical::Center,
                    ..Default::default()
                });
            });
        }
        // Nummern der Punkte stehen daneben, auf einem Scan mit hellem Grund
        for f in self
            .plan
            .flaechen
            .iter()
            .filter(|f| f.art == FlaechenArt::Punkt && sichtbar(f))
        {
            let radius = (f.umriss[2] - f.umriss[0]) as f32 * s / 2.0;
            let Some(nr) = f.nr.as_ref().filter(|_| radius >= PUNKT_LESBAR) else {
                continue;
            };
            let mitte = a.zu_schirm([(f.umriss[0] + f.umriss[2]) / 2.0, f.mitte()[1]]);
            let breite = nr.chars().count() as f32 * 7.5 + 6.0;
            let ecke = Point::new(mitte.x + radius + 4.0, mitte.y - 9.0);
            let schild = Point::new(ecke.x + breite / 2.0, mitte.y);
            if !frei(schild, breite, 18.0) || !ganz_drin(schild, breite, 18.0) {
                continue;
            }
            frame.fill(
                &canvas::Path::rounded_rectangle(ecke, Size::new(breite, 18.0), 4.0.into()),
                Color {
                    a: 0.85,
                    ..stil::FLAECHE
                },
            );
            frame.fill_text(canvas::Text {
                content: nr.clone(),
                position: schild,
                color: stil::BLAU_DUNKEL,
                size: 13.0.into(),
                font: stil::SANS_MITTEL,
                align_x: iced::widget::text::Alignment::Center,
                align_y: iced::alignment::Vertical::Center,
                ..Default::default()
            });
        }
        // Hausnummern, sobald sie lesbar sind
        for f in self
            .plan
            .flaechen
            .iter()
            .filter(|f| f.art != FlaechenArt::Punkt && sichtbar(f))
        {
            let z = zustand(f);
            let inhalt = match (&f.nr, &f.beschriftung) {
                (Some(nr), _) => nr.clone(),
                (None, Some(b)) if z == Zustand::OhneZuordnung => b.clone(),
                (None, Some(b)) if f.art == FlaechenArt::Gebaeude => b.clone(),
                _ => continue,
            };
            let mitte = a.zu_schirm(f.mitte());
            let zeichen = inhalt.chars().count();
            let [x0, y0, x1, y1] = f.umriss.map(|v| v as f32 * s);
            let Some(schrift) = nummer_groesse(s, zeichen, Size::new(x1 - x0, y1 - y0)) else {
                continue;
            };
            let breite = zeichen as f32 * schrift * 0.6;
            if !frei(mitte, breite, schrift) || !ganz_drin(mitte, breite, schrift) {
                continue;
            }
            let farbe = match z {
                Zustand::Pruefen => stil::BERNSTEIN,
                Zustand::Belegt => stil::TINTE,
                _ => stil::GEDAEMPFT,
            };
            frame.fill_text(canvas::Text {
                content: inhalt,
                position: mitte,
                color: farbe,
                size: schrift.into(),
                font: if z == Zustand::Belegt {
                    stil::SANS_MITTEL
                } else {
                    stil::SANS
                },
                align_x: iced::widget::text::Alignment::Center,
                align_y: iced::alignment::Vertical::Center,
                ..Default::default()
            });
        }
        if let (Some(f), Some(k)) = (schwebe, kasten) {
            tooltip(&mut frame, f, k);
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        state: &Ziehen,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.von.is_some() && state.bewegt {
            return mouse::Interaction::Grabbing;
        }
        let a = self.abbildung(bounds.size());
        let bearbeiten = self.bearbeiten.offen && !self.setzen;
        match cursor.position_in(bounds) {
            Some(p) if bearbeiten => {
                zeichnen::bild::mauszeiger(&state.halten, (&a, self.plan, self.bearbeiten), p)
            }
            Some(_) if self.setzen => mouse::Interaction::Crosshair,
            Some(p) if self.treffer(&a, p).is_some() || self.grundstueck(&a, p).is_some() => {
                mouse::Interaction::Pointer
            }
            Some(_) => mouse::Interaction::Grab,
            None => mouse::Interaction::default(),
        }
    }
}

/// Zeilen des Tooltips: Titel, Besitzer, Fundstellen.
pub fn tooltip_zeilen(f: &PlanFlaeche) -> (String, String, String) {
    let titel = match (&f.nr, &f.name) {
        (Some(nr), Some(name)) => trf!("Haus {nr} · {name}", "House {nr} · {name}"),
        (Some(nr), None) => trf!("Haus {nr}", "House {nr}"),
        (None, Some(name)) => name.clone(),
        (None, None) => tr!("Fläche ohne Haus", "Area without house").into(),
    };
    if f.haus_id.is_none() {
        let plan = match &f.beschriftung {
            Some(b) if f.name.as_ref() != Some(b) => trf!(
                "Im Plan: {b}, im Projekt nicht",
                "On the plan: {b}, not in the project"
            ),
            _ => tr!("Keine Hausnummer zugeordnet", "No house number assigned").into(),
        };
        return (
            titel,
            plan,
            tr!(
                "Klick ordnet eine Hausnummer zu",
                "A click assigns a house number"
            )
            .into(),
        );
    }
    let besitzer = match (&f.erste, &f.letzte) {
        (Some(a), Some(b)) if a != b => format!("{a} … {b}"),
        (Some(a), _) => a.clone(),
        _ => tr!("keine Besitzer genannt", "no owners named").into(),
    };
    let fundstellen = trf!(
        "{} Fundstelle{}{}{}",
        "{} source entr{}{}{}",
        f.fundstellen,
        if f.fundstellen == 1 {
            tr!("", "y")
        } else {
            tr!("n", "ies")
        },
        if f.pruefen {
            tr!(", mit Prüfgrund", ", needs review")
        } else {
            ""
        },
        if f.von_hand() {
            tr!(" · von Hand gesetzt", " · placed by hand")
        } else {
            ""
        }
    );
    (titel, besitzer, fundstellen)
}

/// Lage des Tooltips: rechts neben der Fläche, sonst links davon, immer im Bild.
fn tooltip_kasten(a: &Abbildung, f: &PlanFlaeche, groesse: Size) -> Rectangle {
    let (titel, besitzer, fundstellen) = tooltip_zeilen(f);
    // Textbreite geschätzt: Plex Sans ist im Mittel gut halb so breit wie hoch
    let breite = (titel.chars().count() as f32 * 8.6)
        .max(besitzer.chars().count() as f32 * 7.2)
        .max(fundstellen.chars().count() as f32 * 6.6)
        + 26.0;
    let hoehe = 70.0;
    let rechts = a.zu_schirm([f.umriss[2], f.umriss[1]]);
    let links = a.zu_schirm([f.umriss[0], f.umriss[1]]);
    let mut x = rechts.x + 12.0;
    if x + breite > groesse.width - 8.0 {
        x = links.x - 12.0 - breite;
    }
    let x = x.clamp(8.0, (groesse.width - breite - 8.0).max(8.0));
    let y = (rechts.y - 8.0).clamp(8.0, (groesse.height - hoehe - 8.0).max(8.0));
    Rectangle::new(Point::new(x, y), Size::new(breite, hoehe))
}

fn tooltip(frame: &mut Frame, f: &PlanFlaeche, k: Rectangle) {
    let (titel, besitzer, fundstellen) = tooltip_zeilen(f);
    let (x, y, breite, hoehe) = (k.x, k.y, k.width, k.height);
    let kasten =
        canvas::Path::rounded_rectangle(Point::new(x, y), Size::new(breite, hoehe), 8.0.into());
    let schatten = canvas::Path::rounded_rectangle(
        Point::new(x, y + 3.0),
        Size::new(breite, hoehe),
        8.0.into(),
    );
    frame.fill(
        &schatten,
        Color {
            a: 0.12,
            ..stil::TINTE
        },
    );
    frame.fill(&kasten, stil::FLAECHE);
    frame.stroke(
        &kasten,
        Stroke::default().with_color(stil::RAND).with_width(1.0),
    );
    let zeile = |frame: &mut Frame, inhalt: String, dy: f32, groesse: f32, font, farbe| {
        frame.fill_text(canvas::Text {
            content: inhalt,
            position: Point::new(x + 13.0, y + dy),
            color: farbe,
            size: groesse.into(),
            font,
            ..Default::default()
        });
    };
    zeile(frame, titel, 10.0, 15.0, stil::SANS_HALBFETT, stil::TINTE);
    zeile(frame, besitzer, 31.0, 13.0, stil::SANS, stil::TEXT2);
    let farbe = if f.pruefen {
        stil::BERNSTEIN
    } else {
        stil::GEDAEMPFT
    };
    zeile(frame, fundstellen, 49.0, 12.0, stil::SANS, farbe);
}

// ---------- Ansicht ----------

/// Werkzeuge der Karte in der Werkzeugleiste.
pub(crate) fn werkzeuge(p: &ProjektTab) -> Vec<shell::Teil<'_>> {
    let plan = p.plan.is_some();
    let mut teile = vec![
        shell::Teil::Knopf(
            pfad::KARTE,
            tr!("Karte importieren", "Import map"),
            Some(Message::KarteImportieren),
        ),
        shell::Teil::Strich,
        shell::Teil::Knopf(
            pfad::LUPE_MINUS,
            tr!("Verkleinern", "Zoom out"),
            plan.then_some(Message::KarteZoom {
                faktor: 1.0 / 1.5,
                um: None,
            }),
        ),
        shell::Teil::Knopf(
            pfad::LUPE_PLUS,
            tr!("Vergrößern", "Zoom in"),
            plan.then_some(Message::KarteZoom {
                faktor: 1.5,
                um: None,
            }),
        ),
        shell::Teil::Knopf(
            pfad::GANZ,
            tr!("Ganz zeigen", "Show all"),
            plan.then_some(Message::KarteGanz),
        ),
        shell::Teil::Strich,
        shell::Teil::Schalter(
            pfad::STIFT,
            tr!("Karte bearbeiten", "Edit map"),
            p.zeichnen.offen && plan,
            plan.then(|| zeichnen::Nachricht::Umschalten.into()),
        ),
    ];
    if p.plaene.len() > 1 {
        let liste: Vec<PlanWahl> = p
            .plaene
            .iter()
            .map(|x| PlanWahl {
                id: x.id,
                name: match x.jahr {
                    Some(j) => format!("{} ({j})", x.name),
                    None => x.name.clone(),
                },
            })
            .collect();
        let gewaehlt = liste.iter().find(|w| Some(w.id) == p.plan_id).cloned();
        let breite = crate::shell::auswahl_breite(liste.iter().map(|w| w.name.as_str()));
        teile.extend([
            shell::Teil::Strich,
            shell::Teil::Auswahl(
                pick_list(liste, gewaehlt, |w: PlanWahl| Message::PlanWaehlen(w.id))
                    .font(stil::SANS)
                    .text_size(13)
                    .padding([5, 8])
                    .width(breite)
                    .style(stil::auswahl)
                    .into(),
                breite,
            ),
        ]);
    }
    teile
}

#[derive(Debug, Clone, PartialEq)]
struct PlanWahl {
    id: i64,
    name: String,
}

impl std::fmt::Display for PlanWahl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

pub fn leer() -> Element<'static, Message> {
    container(
        column![
            symbol(pfad::KARTE, 40.0, stil::GEDAEMPFT),
            halbfett(tr!("Noch keine Karte", "No map yet"), 22),
            t(tr!("Ein nachgezeichneter Plan als SVG: Die Hausnummern werden erkannt und mit den Häusern der gewählten Zählung abgeglichen. Oder ein Scan als PNG oder JPG: Die Häuser kommen per Klick darauf.", "A redrawn plan as SVG: the house numbers are detected and matched with the houses of the chosen numbering. Or a scan as PNG or JPG: you place the houses on it by clicking."))
                .align_x(Alignment::Center),
            button(t(tr!("Karte importieren …", "Import map …")))
                .padding([7, 16])
                .style(stil::knopf_primaer)
                .on_press(Message::KarteImportieren),
        ]
        .spacing(12)
        .max_width(520)
        .align_x(Alignment::Center),
    )
    .center(Length::Fill)
    .into()
}

fn feldchen(farbe: Color, rand: Color) -> Element<'static, Message> {
    container(Space::new().width(16).height(12))
        .style(move |_| iced::widget::container::Style {
            background: Some(farbe.into()),
            border: stil::rand(rand, 1.0, 3.0),
            ..Default::default()
        })
        .into()
}

fn legende(a: &PlanAnsicht) -> Element<'_, Message> {
    let zahl = |z: Zustand| a.flaechen.iter().filter(|f| zustand(f) == z).count();
    let mut c = column![halbfett(tr!("Legende", "Legend"), 14)].spacing(7);
    for (z, name) in [
        (
            Zustand::Belegt,
            tr!("Haus mit Fundstellen", "House with source entries"),
        ),
        (
            Zustand::Pruefen,
            tr!("Fundstelle zu prüfen", "Source entry needs review"),
        ),
        (
            Zustand::OhneFundstelle,
            tr!("Haus ohne Fundstelle", "House without source entry"),
        ),
        (
            Zustand::OhneZuordnung,
            tr!("ohne Zuordnung", "not assigned"),
        ),
    ] {
        let n = zahl(z);
        if n == 0 && z == Zustand::OhneFundstelle {
            continue;
        }
        let (f, r) = farben(z, FlaechenArt::Haus);
        c = c.push(
            row![
                feldchen(f, r.unwrap_or(f)),
                t(name).width(Length::Fill),
                klein(n.to_string())
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    let punkte = a
        .flaechen
        .iter()
        .filter(|f| f.art == FlaechenArt::Punkt)
        .count();
    if punkte > 0 {
        c = c.push(
            row![
                container(Space::new().width(12).height(12)).style(|_| {
                    iced::widget::container::Style {
                        background: Some(stil::FLAECHE.into()),
                        border: stil::rand(stil::BLAU, 2.0, 6.0),
                        ..Default::default()
                    }
                }),
                t(tr!("von Hand gesetzter Punkt", "point placed by hand")).width(Length::Fill),
                klein(punkte.to_string())
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        );
    }
    let arten = [
        (
            a.flaechen.iter().any(|f| f.art == FlaechenArt::Wasser),
            (stil::WASSER, stil::WASSER),
            tr!("Wasser", "Water"),
        ),
        (
            a.flaechen.iter().any(|f| f.art == FlaechenArt::Strasse)
                || a.zeichnungen.iter().any(|z| z.art == ZeichnungArt::Strasse),
            (zeichnen::bild::STRASSE, zeichnen::bild::STRASSE_RAND),
            tr!("Straße", "Street"),
        ),
        (
            a.zeichnungen
                .iter()
                .any(|z| z.art == ZeichnungArt::Grundstueck),
            (
                Color {
                    a: 0.07,
                    ..stil::GRUEN
                },
                stil::GRUEN,
            ),
            tr!("Grundstück", "Plot"),
        ),
    ];
    for (_, (f, r), name) in arten.into_iter().filter(|x| x.0) {
        c = c.push(
            row![feldchen(f, r), t(name).width(Length::Fill)]
                .spacing(8)
                .align_y(Alignment::Center),
        );
    }
    c.into()
}

fn nummern_knoepfe<'a>(
    liste: impl Iterator<Item = (&'a str, bool, Message)>,
) -> Element<'a, Message> {
    let mut r = row![].spacing(5);
    for (nr, aktiv, m) in liste {
        r = r.push(
            button(text(nr).size(12.5).font(stil::MONO))
                .padding([3, 8])
                .style(stil::filter(aktiv))
                .on_press(m),
        );
    }
    r.wrap().vertical_spacing(5).into()
}

/// Häuser ohne Platz im Plan, zum Setzen.
pub(crate) fn fehlt_liste(p: &ProjektTab) -> Element<'_, Message> {
    let fehlt: &[String] = p
        .plan_abgleich
        .as_ref()
        .map_or(&[], |ab| ab.nur_im_projekt.as_slice());
    let mut c = column![].spacing(8);
    if !fehlt.is_empty() {
        c = c
            .push(halbfett(
                trf!(
                    "Noch nicht auf der Karte ({})",
                    "Not on the map yet ({})",
                    fehlt.len()
                ),
                14,
            ))
            .push(nummern_knoepfe(fehlt.iter().map(|nr| {
                (
                    nr.as_str(),
                    p.karte_setzen.as_ref() == Some(nr),
                    Message::KarteSetzen(nr.clone()),
                )
            })));
    }
    c.into()
}

/// Häuser ohne Platz im Plan (zum Setzen) und die von Hand gesetzten (zum Wegnehmen).
fn setzliste<'a>(p: &'a ProjektTab, a: &'a PlanAnsicht) -> Element<'a, Message> {
    let mut c = column![fehlt_liste(p)].spacing(8);
    let mut hand: Vec<&PlanFlaeche> = a
        .flaechen
        .iter()
        .filter(|f| f.von_hand() && f.nr.is_some())
        .collect();
    hand.sort_by(|a, b| {
        let s = |f: &PlanFlaeche| kern::hausnummer::sortierung(f.nr.as_deref().unwrap_or(""));
        s(a).total_cmp(&s(b))
    });
    if !hand.is_empty() {
        c = c
            .push(halbfett(
                trf!("Von Hand gesetzt ({})", "Placed by hand ({})", hand.len()),
                14,
            ))
            .push(nummern_knoepfe(hand.into_iter().map(|f| {
                (
                    f.nr.as_deref().unwrap_or(""),
                    p.karte_auswahl == Some(f.id),
                    Message::KarteAnwaehlen(f.id),
                )
            })));
    }
    c.into()
}

fn kasten<'a>(inhalt: iced::widget::Column<'a, Message>) -> Element<'a, Message> {
    container(inhalt)
        .padding([12, 12])
        .width(Length::Fill)
        .style(stil::auswahl_karte(true))
        .into()
}

fn seitenleiste<'a>(p: &'a ProjektTab, a: &'a PlanAnsicht) -> Element<'a, Message> {
    let mut unter = vec![a.plan.zaehlung.clone()];
    if let Some(j) = a.plan.jahr {
        unter.push(j.to_string());
    }
    let mut kopf = column![halbfett(a.plan.name.as_str(), 17), klein(unter.join(" · "))].spacing(2);
    if let Some(h) = &a.plan.herkunft {
        kopf = kopf.push(klein(h.as_str()));
    }
    let mut c = column![kopf, ui::linie()].spacing(14);
    // Alles unter dem Kasten scrollt gemeinsam, damit im kleinen Fenster nichts verschwindet.
    let mut unten = column![legende(a)].spacing(14);
    if let Some(ab) = &p.plan_abgleich {
        let zeilen = if a.bild {
            column![t(trf!(
                "{} von {} Häusern auf der Karte",
                "{} of {} houses on the map",
                ab.zugeordnet,
                ab.zugeordnet + ab.nur_im_projekt.len()
            ))]
        } else {
            column![
                halbfett(tr!("Abgleich", "Comparison"), 14),
                t(trf!(
                    "{} von {} Nummern passen",
                    "{} of {} numbers match",
                    ab.zugeordnet,
                    ab.nummern
                )),
                klein(trf!(
                    "{} nur im Plan, {} Häuser nur im Projekt",
                    "only on the plan: {}, only in the project: {}",
                    ab.nur_im_plan.len(),
                    ab.nur_im_projekt.len()
                )),
            ]
        };
        unten = unten.push(ui::linie()).push(zeilen.spacing(4));
    }
    let auswahl = p.karte_auswahl.and_then(|id| a.flaeche(id));
    if let Some(nr) = &p.karte_setzen {
        c = c.push(kasten(
            column![
                halbfett(trf!("Haus {nr} setzen", "Place house {nr}"), 14),
                klein(tr!("Klick auf ein Haus: Die Nummer kommt dazu. Klick auf eine freie Stelle: Dort entsteht ein Punkt. Danach ist die nächste Nummer dran.", "Click a house: the number is added to it. Click an empty spot: a point is created there. Then it is the next number’s turn.")),
                button(t(tr!("Fertig", "Done")))
                    .padding([6, 14])
                    .style(stil::knopf)
                    .on_press(Message::KarteSetzenEnde),
            ]
            .spacing(8),
        ));
    } else if let Some(f) = auswahl.filter(|f| f.nr.is_some()) {
        let nr = f.nr.as_deref().unwrap_or("");
        c = c.push(kasten(
            column![
                halbfett(trf!("Haus {nr}", "House {nr}"), 14),
                klein(tr!(
                    "Von Hand gesetzt. Zum Verschieben von der Karte nehmen und neu setzen.",
                    "Placed by hand. To move it, remove it from the map and place it again."
                )),
                button(t(tr!("Von der Karte nehmen", "Remove from the map")))
                    .padding([6, 14])
                    .style(stil::knopf_primaer)
                    .on_press(Message::KarteWegnehmen),
                row![
                    button(t(tr!("Haus öffnen", "Open house")))
                        .padding([6, 14])
                        .style(stil::knopf)
                        .on_press(Message::KarteKlick(f.id)),
                    button(t(tr!("Schließen", "Close")))
                        .padding([6, 14])
                        .style(stil::knopf)
                        .on_press(Message::KarteAuswahlWeg),
                ]
                .spacing(8),
            ]
            .spacing(8),
        ));
    } else if let Some(f) = auswahl {
        let mut k = column![halbfett(
            tr!("Hausnummer zuordnen", "Assign house number"),
            14
        )]
        .spacing(8);
        k = k.push(klein(match (&f.beschriftung, &f.name) {
            (Some(b), _) => trf!("Im Plan steht „{b}“.", "The plan says “{b}”."),
            (None, Some(n)) => n.clone(),
            (None, None) => tr!(
                "Die Fläche hat im Plan keine Beschriftung.",
                "The area has no label on the plan."
            )
            .into(),
        }));
        k = k.push(
            text_input(
                tr!("Hausnummer, etwa 101 ½", "House number, e.g. 101 ½"),
                &p.karte_nummer,
            )
            .on_input(Message::KarteNummer)
            .on_submit(Message::KarteZuordnen)
            .font(stil::SANS)
            .size(14)
            .padding([6, 10])
            .style(stil::feld),
        );
        k = k.push(
            row![
                button(t(tr!("Zuordnen", "Assign")))
                    .padding([6, 14])
                    .style(stil::knopf_primaer)
                    .on_press(Message::KarteZuordnen),
                button(t(tr!("Abbrechen", "Cancel")))
                    .padding([6, 14])
                    .style(stil::knopf)
                    .on_press(Message::KarteAuswahlWeg),
            ]
            .spacing(8),
        );
        c = c.push(kasten(k));
    }
    if a.zeichnungen.iter().any(|z| z.von.or(z.bis).is_some()) {
        unten = unten.push(ui::linie()).push(zeichnen::stand_im_jahr(p));
    }
    unten = unten.push(ui::linie()).push(setzliste(p, a)).push(klein(
        tr!("Mausrad zoomt, Ziehen verschiebt. Klick auf ein Haus oder sein Grundstück zeigt es hier; Klick auf eine Fläche ohne Haus ordnet eine Nummer zu.", "The mouse wheel zooms, dragging moves. A click on a house or its plot shows it here; a click on an area without a house assigns a number."),
    ));
    c = c.push(
        scrollable(container(unten).padding(iced::Padding::ZERO.right(12)))
            .height(Length::Fill)
            .width(Length::Fill),
    );
    container(c.height(Length::Fill))
        .padding([18, 18])
        .width(Length::Fill)
        .height(Length::Fill)
        .style(stil::weiss)
        .into()
}

/// Der Workspace Karte.
pub fn teile<'a>(p: &'a ProjektTab, a: &'a PlanAnsicht) -> Vec<Teil<'a>> {
    let daneben = p
        .haus_neben_der_karte()
        .filter(|h| h.zaehlung_id == a.plan.zaehlung_id);
    let bild = canvas::Canvas::new(Kartenbild {
        plan: a,
        sicht: p.karten_sicht,
        schwebe: p.karte_schwebe,
        auswahl: p.karte_auswahl,
        setzen: p.karte_setzen.is_some(),
        daneben: daneben.map(|h| h.nr.as_str()),
        ki: p.ki_taetigkeit.as_ref(),
        bearbeiten: &p.zeichnen,
    })
    .width(Length::Fill)
    .height(Length::Fill);
    let bild: Element<'_, Message> = match &p.plan_bild {
        Some((_, scan)) if p.zeichnen.zeigt(Ebene::Bild) => iced::widget::stack![
            canvas::Canvas::new(Scan {
                bild: scan,
                rahmen: a.rahmen,
                sicht: p.karten_sicht,
            })
            .width(Length::Fill)
            .height(Length::Fill),
            bild,
        ]
        .into(),
        _ => bild.into(),
    };
    let bild = container(bild)
        .id(kartenflaeche())
        .width(Length::Fill)
        .height(Length::Fill);
    let karte = Teil::mitte(tr!("Karte", "Map"), bild);
    if p.zeichnen.offen {
        let breite = Breite::Anteil(0.182, 220.0, 262.0);
        return vec![
            Teil::neu(
                Bereich::Liste,
                "plan",
                tr!("Plan", "Plan"),
                breite,
                zeichnen::plan(p, a),
            ),
            karte,
            Teil::neu(
                Bereich::Daneben,
                "werkzeug",
                tr!("Werkzeug", "Tool"),
                breite,
                zeichnen::werkzeug(p, a),
            ),
        ];
    }
    // Haus und Legende stehen an derselben Stelle
    let rechts = match daneben {
        Some(h) => Teil::neu(
            Bereich::Daneben,
            "haus",
            tr!("Haus", "House"),
            Breite::Anteil(3.0 / 7.0, 320.0, 900.0),
            crate::haeuser::neben_der_karte(p, h),
        ),
        None => Teil::neu(
            Bereich::Daneben,
            "legende",
            tr!("Plan", "Plan"),
            Breite::Anteil(0.3, 260.0, 300.0),
            seitenleiste(p, a),
        ),
    };
    vec![karte, rechts]
}

// ---------- Import ----------

fn feld<'a>(
    name: &'a str,
    wert: &'a str,
    nachricht: fn(String) -> Message,
) -> Element<'a, Message> {
    column![
        klein(name),
        text_input("", wert)
            .on_input(nachricht)
            .on_submit(Message::KarteImpImportieren)
            .font(stil::SANS)
            .size(14)
            .padding([6, 10])
            .style(stil::feld),
    ]
    .spacing(3)
    .width(Length::Fill)
    .into()
}

fn angaben<'a>(p: &'a ProjektTab, imp: &'a KartenImport) -> Element<'a, Message> {
    let liste = crate::zaehlungen::wahl(&p.zaehlungen);
    let gewaehlt = liste.iter().find(|w| Some(w.id) == imp.zaehlung).cloned();
    let zaehlung = column![
        klein(tr!(
            "Zählung der Hausnummern im Plan",
            "Numbering of the houses on the plan"
        )),
        pick_list(liste, gewaehlt, |w: crate::zaehlungen::ZaehlungWahl| {
            Message::KarteImpZaehlung(w.id)
        })
        .placeholder(tr!("Zählung wählen", "Choose numbering"))
        .font(stil::SANS)
        .text_size(14)
        .padding([6, 10])
        .width(Length::Fill)
        .style(stil::auswahl),
    ]
    .spacing(3)
    .width(Length::Fill);
    column![
        container(
            column![
                halbfett(tr!("Plan", "Plan"), 16),
                text(match imp.grundlage {
                    Grundlage::Svg(_) => tr!("Die Hausnummern werden aus den Beschriftungen gelesen und der Fläche zugeordnet, in der sie stehen.", "The house numbers are read from the labels and assigned to the area they are in."),
                    Grundlage::Bild(_) => tr!("Das Bild kommt unverändert ins Projekt. Danach kommen die Häuser der gewählten Zählung per Klick darauf.", "The image goes into the project unchanged. You then place the houses of the chosen numbering on it by clicking."),
                })
                    .size(13)
                    .font(stil::SANS)
                    .style(stil::text2),
                row![
                    feld(tr!("Name", "Name"), &imp.name, Message::KarteImpName),
                    feld(tr!("Jahr", "Year"), &imp.jahr, Message::KarteImpJahr),
                ]
                .spacing(12),
                row![
                    feld(tr!("Quelle oder Herkunft", "Source or provenance"), &imp.herkunft, Message::KarteImpHerkunft),
                    zaehlung,
                ]
                .spacing(12),
            ]
            .spacing(12),
        )
        .padding([16, 18])
        .width(Length::Fill)
        .style(stil::karte),
        row![
            Space::new().width(Length::Fill),
            button(t(tr!("Importieren", "Import")))
                .padding([7, 16])
                .style(stil::knopf_primaer)
                .on_press(Message::KarteImpImportieren),
        ],
    ]
    .spacing(16)
    .into()
}

fn nummern<'a>(liste: &'a [String], leer: &'a str) -> Element<'a, Message> {
    if liste.is_empty() {
        return klein(leer).into();
    }
    let mut r = row![].spacing(5);
    for nr in liste {
        r = r.push(
            container(text(nr.as_str()).size(12.5).font(stil::MONO))
                .padding([3, 7])
                .style(|_| iced::widget::container::Style {
                    background: Some(stil::GRUND_HELL.into()),
                    border: stil::rand(stil::LINIE, 1.0, 5.0),
                    ..Default::default()
                }),
        );
    }
    r.wrap().vertical_spacing(5).into()
}

fn abgleich<'a>(p: &'a ProjektTab, e: &'a PlanImport) -> Element<'a, Message> {
    let spalte =
        |titel: &'a str, zahl: usize, erklaerung: &'a str, inhalt: Element<'a, Message>| {
            container(
                column![
                    row![halbfett(titel, 15), halbfett(zahl.to_string(), 15)].spacing(8),
                    klein(erklaerung),
                    inhalt,
                ]
                .spacing(8),
            )
            .padding([14, 16])
            .width(Length::FillPortion(1))
            .style(stil::karte)
        };
    let zaehlung = p
        .plan
        .as_ref()
        .map(|a| a.plan.zaehlung.as_str())
        .unwrap_or("");
    let mut kopf = column![halbfett(
        trf!(
            "{} Flächen, {} Hausnummern erkannt ({zaehlung})",
            "{} areas, {} house numbers detected ({zaehlung})",
            e.flaechen,
            e.nummern
        ),
        17
    ),]
    .spacing(4);
    if !e.unklar.is_empty() {
        kopf = kopf.push(
            text(trf!(
                "Nicht als Hausnummer gelesen: {}",
                "Not read as a house number: {}",
                e.unklar.join(" · ")
            ))
            .size(13)
            .font(stil::SANS)
            .style(stil::bernstein),
        );
    }
    let spalten = row![
        spalte(
            tr!("Passt", "Matches"),
            e.zugeordnet,
            tr!(
                "Nummer im Plan und Haus im Projekt: verknüpft.",
                "Number on the plan and house in the project: linked."
            ),
            klein(tr!(
                "Diese Flächen zeigen auf der Karte ihr Haus.",
                "These areas show their house on the map."
            ))
            .into()
        ),
        spalte(
            tr!("Nur im Plan", "Only on the plan"),
            e.nur_im_plan.len(),
            tr!(
                "Im Plan, aber kein Haus dieser Nummer in der Zählung.",
                "On the plan, but the numbering has no house with this number."
            ),
            nummern(&e.nur_im_plan, tr!("Keine.", "None."))
        ),
        spalte(
            tr!("Nur im Projekt", "Only in the project"),
            e.nur_im_projekt.len(),
            tr!(
                "Häuser der Zählung ohne Fläche im Plan.",
                "Houses of the numbering without an area on the plan."
            ),
            nummern(&e.nur_im_projekt, tr!("Keine.", "None."))
        ),
    ]
    .spacing(14);
    column![
        kopf,
        scrollable(spalten).height(Length::Shrink),
        row![
            klein(tr!("Flächen ohne Haus lassen sich auf der Karte per Klick zuordnen. Strg+Z nimmt den Import zurück.", "Areas without a house can be assigned on the map by clicking. Ctrl+Z undoes the import."))
                .width(Length::Fill),
            button(t(tr!("Zur Karte", "To the map")))
                .padding([7, 16])
                .style(stil::knopf_primaer)
                .on_press(Message::KarteImpFertig),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    ]
    .spacing(14)
    .into()
}

/// Der Import; ersetzt den Inhalt des Workspace, solange er offen ist.
pub fn import_ansicht<'a>(p: &'a ProjektTab, imp: &'a KartenImport) -> Element<'a, Message> {
    let datei = imp
        .pfad
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut kopf = row![
        column![
            halbfett(tr!("Karte importieren", "Import map"), 22),
            klein(format!("{datei}, {} kB", imp.grundlage.groesse() / 1024)),
            klein(trf!(
                "Neuer Plan im Projekt „{}“",
                "New plan in the project “{}”",
                p.name
            )),
        ]
        .spacing(2)
        .width(Length::Fill),
    ]
    .spacing(28)
    .align_y(Alignment::Center);
    if imp.ergebnis.is_none() {
        kopf = kopf.push(
            button(t(tr!("Abbrechen", "Cancel")))
                .padding([6, 12])
                .style(stil::knopf)
                .on_press(Message::KarteImpAbbrechen),
        );
    }
    let inhalt = match &imp.ergebnis {
        None => angaben(p, imp),
        Some(e) => abgleich(p, e),
    };
    column![
        container(kopf)
            .padding([16, 24])
            .width(Length::Fill)
            .style(stil::weiss),
        ui::linie(),
        container(container(inhalt).max_width(1180).height(Length::Fill))
            .padding([18, 24])
            .center_x(Length::Fill)
            .height(Length::Fill)
    ]
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hausnummern_bleiben_auf_kleiner_karte_lesbar() {
        let haus = |s: f32| Size::new(50.0 * s, 50.0 * s);
        assert_eq!(nummer_groesse(1.0, 2, haus(1.0)), Some(11.0));
        assert_eq!(nummer_groesse(5.0, 2, haus(5.0)), Some(14.0));
        // etwas zu klein für die übliche Schrift, die Nummer passt aber ins Haus
        assert_eq!(nummer_groesse(0.5, 5, haus(0.5)), Some(NUMMER_MIN));
        // sie stünde über den Rand
        assert_eq!(nummer_groesse(0.5, 6, haus(0.5)), None);
        assert_eq!(nummer_groesse(0.15, 1, haus(0.15)), None);
    }
}
