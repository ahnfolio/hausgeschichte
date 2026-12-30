//! Fundstellen-Maske: eine Stelle in einer Quelle mit den Personen, die dort genannt sind.

use iced::widget::{
    Space, button, column, container, pick_list, row, scrollable, text, text_editor, text_input,
};
use iced::{Alignment, Element, Length};
use kern::{ErfassteNennung, Erfassung, Pruefstand};

use crate::anzeige;
use crate::app::{
    App, ErfFeld, ErfassungsEntwurf, GebaeudeFeld, Message, ProjektTab, Workspace, ZeilenEntwurf,
    ZeilenFeld,
};
use crate::stil;
use crate::ui::{self, halbfett, klein, pfad, symbol, t};

/// Rolle einer neuen Zeile, wenn es keine vorige gibt.
const ROLLE_ANFANG: &str = "Besitzer";

fn neue_zeile(vorige: Option<&ZeilenEntwurf>) -> ZeilenEntwurf {
    ZeilenEntwurf {
        rolle: vorige
            .map(|z| z.rolle.clone())
            .filter(|r| !r.trim().is_empty())
            .unwrap_or_else(|| ROLLE_ANFANG.into()),
        ..Default::default()
    }
}

fn jahr(zeile: usize, wert: &str) -> Result<Option<i32>, String> {
    let wert = wert.trim();
    if wert.is_empty() {
        return Ok(None);
    }
    match wert.parse::<i32>() {
        Ok(j) if (500..=2100).contains(&j) => Ok(Some(j)),
        _ => Err(trf!(
            "Zeile {zeile}: „{wert}“ ist keine Jahreszahl. Bitte etwa 1850 eingeben oder das Feld leer lassen.",
            "Line {zeile}: “{wert}” is not a year. Please enter something like 1850 or leave the field empty."
        )),
    }
}

/// Wandelt den Entwurf in die Erfassung des Kerns.
fn erfassung(e: &ErfassungsEntwurf) -> Result<Erfassung, String> {
    let quelle = e
        .quelle
        .ok_or(tr!("Bitte eine Quelle wählen.", "Please choose a source."))?;
    let mut nennungen = Vec::new();
    for (i, z) in e.zeilen.iter().enumerate() {
        nennungen.push(ErfassteNennung {
            ereignis: z.ereignis,
            rolle: z.rolle.clone(),
            vorname: z.vorname.clone(),
            nachname: z.nachname.clone(),
            beruf: z.beruf.clone(),
            zusatz: z.zusatz.clone(),
            jahr: jahr(i + 1, &z.jahr)?,
            folge: z.folge,
        });
    }
    let original = e.originaltext.text();
    Ok(Erfassung {
        quelle,
        angabe: e.angabe.clone(),
        haus: e.haus.clone(),
        // der Editor hängt ein Zeilenende an
        originaltext: original.trim_end_matches('\n').to_string(),
        bemerkung: e.bemerkung.clone(),
        nennungen,
        gebaeude: e.gebaeude.clone(),
    })
}

/// Gebäudearten zur Auswahl: die vorhandenen, im leeren Projekt die üblichen.
const ARTEN_ANFANG: [&str; 6] = [
    "Wohnhaus",
    "Scheuer",
    "Stallung",
    "Schweinstall",
    "Kalterhaus",
    "Nebenbau",
];
/// So viele vorhandene Arten stehen in der Auswahl.
const ARTEN_HOECHSTENS: usize = 40;

fn gebaeude_arten(p: &ProjektTab) -> Vec<String> {
    let mut arten = p.projekt.gebaeudearten().unwrap_or_default();
    arten.truncate(ARTEN_HOECHSTENS);
    if arten.is_empty() {
        arten = ARTEN_ANFANG.iter().map(|a| a.to_string()).collect();
    }
    arten
}

fn entwurf_von(p: &ProjektTab, id: i64) -> Result<Option<ErfassungsEntwurf>, String> {
    let Some(e) = p.projekt.erfassung_von(id).map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let vorher = Some(e.clone());
    let mut zeilen: Vec<ZeilenEntwurf> = e
        .nennungen
        .into_iter()
        .map(|n| ZeilenEntwurf {
            ereignis: n.ereignis,
            rolle: n.rolle,
            vorname: n.vorname,
            nachname: n.nachname,
            beruf: n.beruf,
            zusatz: n.zusatz,
            jahr: n.jahr.map(|j| j.to_string()).unwrap_or_default(),
            folge: n.folge,
        })
        .collect();
    if zeilen.is_empty() {
        zeilen.push(neue_zeile(None));
    }
    let fundstelle = p.projekt.fundstelle(id).map_err(|e| e.to_string())?;
    let aus_lesepult = fundstelle.as_ref().is_some_and(|f| f.lesepult.is_some());
    // was nur im Lesepult zu klären ist, lässt sich hier nicht als geprüft markieren
    let pruefbar = fundstelle.as_ref().is_some_and(|f| match f.pruefstand {
        Pruefstand::Geprueft => false,
        Pruefstand::Unsicher => f.lesepult.is_none(),
        Pruefstand::KiUngeprueft | Pruefstand::KiUnsicher => true,
    });
    let lesepult_angaben = fundstelle.as_ref().map(eigene_angaben).unwrap_or_default();
    let pruefgruende = fundstelle
        .filter(|f| f.status_pruefen)
        .map(|f| f.pruefgruende)
        .unwrap_or_default();
    Ok(Some(ErfassungsEntwurf {
        aus_pruefen: false,
        pruefbar,
        aus_lesepult,
        lesepult_angaben,
        pruefgruende,
        vorher,
        id: Some(id),
        quelle: Some(e.quelle),
        angabe: e.angabe,
        haus: e.haus,
        originaltext: text_editor::Content::with_text(&e.originaltext),
        bemerkung: e.bemerkung,
        zeilen,
        gebaeude: e.gebaeude,
        gebaeude_arten: gebaeude_arten(p),
    }))
}

fn eigene_angaben(f: &kern::FundstelleDetail) -> Vec<kern::EigeneAngabe> {
    let eintrag = f.lesepult.iter().flat_map(|l| l.angaben.clone());
    let personen = f.nennungen.iter().flat_map(|n| {
        let angaben = n.lesepult.iter().flat_map(|l| &l.angaben);
        angaben.map(|a| kern::EigeneAngabe {
            name: format!("{}, {}", a.name, n.name()),
            wert: a.wert.clone(),
        })
    });
    eintrag.chain(personen).collect()
}

/// Fehler, wenn ein anderes Programm die offene Fundstelle geändert oder gelöscht hat.
fn unveraendert(p: &ProjektTab) -> Result<(), String> {
    let Some(e) = &p.erfassung else { return Ok(()) };
    let Some(id) = e.id else { return Ok(()) };
    if p.projekt.erfassung_von(id).map_err(|e| e.to_string())? == e.vorher {
        return Ok(());
    }
    Err(tr!("Ein anderes Programm hat diese Fundstelle inzwischen geändert. Damit nichts verloren geht, bitte abbrechen und sie neu öffnen.", "Another program has changed this source entry in the meantime. So that nothing gets lost, please cancel and open it again.").into())
}

/// Verarbeitet die Nachrichten der Fundstellen-Maske.
pub fn update(app: &mut App, m: Message) {
    let Some(p) = app.projekt_mut() else { return };
    let mut meldung: Option<(String, bool)> = None;
    match m {
        Message::FundstelleNeu => {
            if p.quellen.is_empty() {
                meldung = Some((
                    tr!("Für eine Fundstelle braucht es zuerst eine Quelle. Lege sie unter Quellen › Neue Quelle an.", "A source entry needs a source first. Create one under Sources › New source.").into(),
                    true,
                ));
            } else {
                let quelle = match p.workspace {
                    Workspace::Quellen => p.quelle_gewaehlt,
                    _ => p.letzte_quelle.or(p.quelle_gewaehlt),
                }
                .filter(|id| p.quellen.iter().any(|q| q.id == *id))
                .or(p.quellen.first().map(|q| q.id));
                let haus = match (p.workspace, &p.haus) {
                    (Workspace::Haeuser, Some(h)) => h.nr.clone(),
                    (Workspace::Karte, _) => p
                        .haus_neben_der_karte()
                        .map_or_else(String::new, |h| h.nr.clone()),
                    _ => String::new(),
                };
                p.erfassung = Some(ErfassungsEntwurf {
                    id: None,
                    quelle,
                    angabe: String::new(),
                    haus,
                    originaltext: text_editor::Content::new(),
                    bemerkung: String::new(),
                    zeilen: vec![neue_zeile(None)],
                    gebaeude: Vec::new(),
                    gebaeude_arten: gebaeude_arten(p),
                    aus_pruefen: false,
                    pruefbar: false,
                    pruefgruende: Vec::new(),
                    aus_lesepult: false,
                    lesepult_angaben: Vec::new(),
                    vorher: None,
                });
            }
        }
        Message::FundstelleBearbeiten(id) => match entwurf_von(p, id) {
            Ok(Some(e)) => p.erfassung = Some(e),
            Ok(None) => {
                meldung = Some((
                    tr!(
                        "Diese Fundstelle gibt es nicht mehr.",
                        "This source entry no longer exists."
                    )
                    .into(),
                    true,
                ))
            }
            Err(e) => meldung = Some((e, true)),
        },
        Message::ErfAbbrechen => p.erfassung = None,
        Message::ErfQuelle(id) => {
            if let Some(e) = p.erfassung.as_mut() {
                e.quelle = Some(id);
            }
        }
        Message::ErfFeld(feld, wert) => {
            if let Some(e) = p.erfassung.as_mut() {
                *match feld {
                    ErfFeld::Angabe => &mut e.angabe,
                    ErfFeld::Haus => &mut e.haus,
                    ErfFeld::Bemerkung => &mut e.bemerkung,
                } = wert;
            }
        }
        Message::ErfOriginal(aktion) => {
            if let Some(e) = p.erfassung.as_mut() {
                e.originaltext.perform(aktion);
            }
        }
        Message::ErfZeile(i, feld, wert) => {
            if let Some(z) = p.erfassung.as_mut().and_then(|e| e.zeilen.get_mut(i)) {
                *match feld {
                    ZeilenFeld::Rolle => &mut z.rolle,
                    ZeilenFeld::Vorname => &mut z.vorname,
                    ZeilenFeld::Nachname => &mut z.nachname,
                    ZeilenFeld::Beruf => &mut z.beruf,
                    ZeilenFeld::Zusatz => &mut z.zusatz,
                    ZeilenFeld::Jahr => &mut z.jahr,
                } = wert;
            }
        }
        Message::ErfZeileFolge(i) => {
            if let Some(z) = p.erfassung.as_mut().and_then(|e| e.zeilen.get_mut(i)) {
                z.folge = match z.folge {
                    None => Some(kern::Folge::Gemeinsam),
                    Some(kern::Folge::Gemeinsam) => Some(kern::Folge::Nachfolger),
                    Some(kern::Folge::Nachfolger) => None,
                };
            }
        }
        Message::ErfGebaeude(i, feld, wert) => {
            if let Some(g) = p.erfassung.as_mut().and_then(|e| e.gebaeude.get_mut(i)) {
                if feld == GebaeudeFeld::Datum {
                    // ein ISO-Datum aus der Quelle passt nicht mehr zum geänderten Text
                    g.datum_iso = None;
                }
                *match feld {
                    GebaeudeFeld::Art => &mut g.art,
                    GebaeudeFeld::Wert => &mut g.wert,
                    GebaeudeFeld::WertNeu => &mut g.wert_neu,
                    GebaeudeFeld::Datum => &mut g.datum,
                    GebaeudeFeld::Bemerkung => &mut g.bemerkung,
                } = wert;
            }
        }
        Message::ErfGebaeudeNeu => {
            if let Some(e) = p.erfassung.as_mut() {
                e.gebaeude.push(kern::ErfasstesGebaeude::default());
            }
        }
        Message::ErfGebaeudeWeg(i) => {
            if let Some(e) = p.erfassung.as_mut()
                && i < e.gebaeude.len()
            {
                e.gebaeude.remove(i);
            }
        }
        Message::ErfZeileNeu => {
            if let Some(e) = p.erfassung.as_mut() {
                let z = neue_zeile(e.zeilen.last());
                e.zeilen.push(z);
            }
        }
        Message::ErfZeileWeg(i) => {
            if let Some(e) = p.erfassung.as_mut()
                && i < e.zeilen.len()
            {
                e.zeilen.remove(i);
                if e.zeilen.is_empty() {
                    e.zeilen.push(neue_zeile(None));
                }
            }
        }
        Message::ErfSpeichern | Message::ErfSpeichernGeprueft => {
            let geprueft = matches!(m, Message::ErfSpeichernGeprueft);
            if let Some(e) = p.erfassung.as_ref() {
                meldung = Some(speichern(p, e.id, geprueft).unwrap_or_else(|f| (f, true)));
            }
        }
        Message::PruefenBerichtigen | Message::FundstelleBerichtigen(_) => {
            let id = match m {
                Message::FundstelleBerichtigen(id) => Some(id),
                _ => p.pruef_aktuell.as_ref().map(|f| f.id),
            };
            if let Some(id) = id {
                match entwurf_von(p, id) {
                    Ok(Some(mut e)) => {
                        e.aus_pruefen = true;
                        p.erfassung = Some(e);
                    }
                    Ok(None) => {
                        meldung = Some((
                            tr!(
                                "Diese Fundstelle gibt es nicht mehr.",
                                "This source entry no longer exists."
                            )
                            .into(),
                            true,
                        ))
                    }
                    Err(e) => meldung = Some((e, true)),
                }
            }
        }
        Message::FundstelleLoeschen => {
            if let Some(id) = p.erfassung.as_ref().and_then(|e| e.id) {
                meldung = Some(
                    match unveraendert(p).and_then(|()| {
                        p.aendern(tr!("Fundstelle löschen", "Delete source entry"), |pr| {
                            pr.fundstelle_loeschen(id)
                        })
                    }) {
                        Ok(()) => {
                            p.erfassung = None;
                            match p.neu_laden() {
                                Ok(()) => (
                                    tr!(
                                        "Fundstelle gelöscht. Strg+Z holt sie zurück.",
                                        "Source entry deleted. Ctrl+Z brings it back."
                                    )
                                    .into(),
                                    false,
                                ),
                                Err(e) => (e.to_string(), true),
                            }
                        }
                        Err(e) => (e, true),
                    },
                );
            }
        }
        _ => {}
    }
    if let Some((text, fehler)) = meldung {
        app.melden(text, fehler);
    }
}

/// Speichert die Maske; danach ist das Haus der Fundstelle offen, ohne Haus ihre Quelle.
/// Aus „Prüfen“ geöffnet geht es zurück in die Prüfliste, auf Wunsch als geprüft markiert.
fn speichern(
    p: &mut ProjektTab,
    id: Option<i64>,
    geprueft: bool,
) -> Result<(String, bool), String> {
    let entwurf = p
        .erfassung
        .as_ref()
        .ok_or(tr!("Keine Fundstelle offen.", "No source entry open."))?;
    let (aus_pruefen, pruefbar) = (entwurf.aus_pruefen, entwurf.pruefbar);
    let e = erfassung(entwurf)?;
    let was = match (aus_pruefen, id.is_some()) {
        (true, _) => tr!("Fundstelle berichtigen", "Correct source entry"),
        (false, true) => tr!("Fundstelle ändern", "Change source entry"),
        (false, false) => tr!("Fundstelle anlegen", "Create source entry"),
    };
    unveraendert(p)?;
    let fid = p.aendern(was, |pr| {
        let fid = pr.fundstelle_speichern(id, &e)?;
        if geprueft {
            pr.als_geprueft(fid)?;
        }
        Ok::<_, kern::Fehler>(fid)
    })?;
    p.erfassung = None;
    if aus_pruefen {
        p.workspace = Workspace::Pruefen;
        p.neu_laden().map_err(|e| e.to_string())?;
        return Ok((
            if geprueft {
                tr!(
                    "Berichtigt und als geprüft markiert. Weiter mit der nächsten Stelle.",
                    "Corrected and marked as reviewed. On to the next entry."
                )
                .into()
            } else if !pruefbar {
                tr!("Berichtigt.", "Corrected.").into()
            } else {
                tr!(
                    "Berichtigt. Die Stelle bleibt zu prüfen.",
                    "Corrected. The entry still needs review."
                )
                .into()
            },
            false,
        ));
    }
    p.letzte_quelle = Some(e.quelle);
    let f = p
        .projekt
        .fundstelle(fid)
        .map_err(|e| e.to_string())?
        .ok_or(tr!(
            "Die Fundstelle wurde nicht gefunden.",
            "The source entry was not found."
        ))?;
    match &f.haus {
        Some(nr) => {
            // neben der Karte bearbeitet: Dort geht es weiter, `neu_laden` frischt das Haus auf
            if p.haus_neben_der_karte().is_none_or(|h| h.nr != *nr) {
                p.workspace = Workspace::Haeuser;
                p.haus = p.projekt.haus_ansicht(nr).map_err(|e| e.to_string())?;
                p.auswahl = None;
            }
        }
        None => {
            p.workspace = Workspace::Quellen;
            p.quelle_gewaehlt = Some(f.quelle_id);
            p.quelle_entwurf = None;
        }
    }
    p.neu_laden().map_err(|e| e.to_string())?;
    let wo = match &f.haus {
        Some(nr) => trf!(", Haus {nr}", ", house {nr}"),
        None => String::new(),
    };
    Ok((
        trf!(
            "Gespeichert: {}, {}{wo}",
            "Saved: {}, {}{wo}",
            f.quelle_titel,
            f.angabe
        ),
        false,
    ))
}

/// Eine Quelle in der Auswahlliste.
#[derive(Debug, Clone, PartialEq)]
struct QuelleWahl {
    id: i64,
    titel: String,
}

impl std::fmt::Display for QuelleWahl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.titel)
    }
}

fn beschriftet<'a>(name: &'a str, inhalt: Element<'a, Message>) -> Element<'a, Message> {
    column![klein(name), inhalt].spacing(3).into()
}

fn eingabe<'a>(
    platzhalter: &'a str,
    wert: &'a str,
    nachricht: impl Fn(String) -> Message + 'a,
) -> Element<'a, Message> {
    text_input(platzhalter, wert)
        .on_input(nachricht)
        .on_submit(Message::ErfSpeichern)
        .font(stil::SANS)
        .size(14)
        .padding([6, 10])
        .style(stil::feld)
        .into()
}

/// Anteile der Spalten in der Personentabelle: Rolle, Vorname, Nachname, Beruf, Zusatz, Jahr.
const SPALTEN: [u16; 6] = [3, 4, 4, 4, 3, 2];
/// Breite der Spalte „Folge“ (Knopf „–“ / „und“ / „nun“).
const FOLGE_BREITE: f32 = 46.0;

fn personen_zeile<'a>(i: usize, z: &'a ZeilenEntwurf) -> Element<'a, Message> {
    let feld = |platzhalter: &'a str, wert: &'a str, f: ZeilenFeld, anteil: u16| {
        container(eingabe(platzhalter, wert, move |w| {
            Message::ErfZeile(i, f, w)
        }))
        .width(Length::FillPortion(anteil))
    };
    // Folge zur vorigen Zeile: „und“ (gemeinsam) oder „nun“ (Nachfolger)
    let folge: Element<'a, Message> = if i == 0 {
        Space::new().width(FOLGE_BREITE).into()
    } else {
        button(
            container(
                text(match z.folge {
                    None => "–",
                    Some(kern::Folge::Gemeinsam) => tr!("und", "and"),
                    Some(kern::Folge::Nachfolger) => tr!("nun", "now"),
                })
                .size(13)
                .font(stil::SANS),
            )
            .center_x(Length::Fill),
        )
        .width(FOLGE_BREITE)
        .padding([5, 4])
        .style(stil::filter(z.folge.is_some()))
        .on_press(Message::ErfZeileFolge(i))
        .into()
    };
    row![
        folge,
        feld(
            kern::erfassen::ROLLE_STANDARD,
            &z.rolle,
            ZeilenFeld::Rolle,
            SPALTEN[0]
        ),
        feld("", &z.vorname, ZeilenFeld::Vorname, SPALTEN[1]),
        feld("", &z.nachname, ZeilenFeld::Nachname, SPALTEN[2]),
        feld("", &z.beruf, ZeilenFeld::Beruf, SPALTEN[3]),
        feld("", &z.zusatz, ZeilenFeld::Zusatz, SPALTEN[4]),
        feld("", &z.jahr, ZeilenFeld::Jahr, SPALTEN[5]),
        button(symbol(pfad::KREUZ, 14.0, stil::GEDAEMPFT))
            .padding(6)
            .style(stil::flach)
            .on_press(Message::ErfZeileWeg(i)),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

/// Anteile der Spalten in der Gebäudetabelle: Art, Wert, Wert neu, Datum/Jahr, Bemerkung.
const GEBAEUDE_SPALTEN: [u16; 5] = [5, 3, 3, 4, 4];
/// Breite der Auswahl vorhandener Arten neben dem Feld „Art“.
const ARTEN_BREITE: f32 = 34.0;

fn gebaeude_zeile<'a>(
    i: usize,
    g: &'a kern::ErfasstesGebaeude,
    arten: &'a [String],
) -> Element<'a, Message> {
    let feld = |platzhalter: &'a str, wert: &'a str, f: GebaeudeFeld, anteil: u16| {
        container(eingabe(platzhalter, wert, move |w| {
            Message::ErfGebaeude(i, f, w)
        }))
        .width(Length::FillPortion(anteil))
    };
    let art = row![
        eingabe("", &g.art, move |w| Message::ErfGebaeude(
            i,
            GebaeudeFeld::Art,
            w
        )),
        pick_list(arten, None::<String>, move |a: String| {
            Message::ErfGebaeude(i, GebaeudeFeld::Art, a)
        })
        .placeholder("")
        .font(stil::SANS)
        .text_size(14)
        .padding([6, 6])
        .width(ARTEN_BREITE)
        .style(stil::auswahl),
    ]
    .spacing(4)
    .align_y(Alignment::Center);
    row![
        container(art).width(Length::FillPortion(GEBAEUDE_SPALTEN[0])),
        feld("", &g.wert, GebaeudeFeld::Wert, GEBAEUDE_SPALTEN[1]),
        feld("", &g.wert_neu, GebaeudeFeld::WertNeu, GEBAEUDE_SPALTEN[2]),
        feld("", &g.datum, GebaeudeFeld::Datum, GEBAEUDE_SPALTEN[3]),
        feld(
            "",
            &g.bemerkung,
            GebaeudeFeld::Bemerkung,
            GEBAEUDE_SPALTEN[4]
        ),
        button(symbol(pfad::KREUZ, 14.0, stil::GEDAEMPFT))
            .padding(6)
            .style(stil::flach)
            .on_press(Message::ErfGebaeudeWeg(i)),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

/// Abschnitt „Gebäude und Werte“ der Maske; ohne Gebäude nur eine Zeile.
fn gebaeude_abschnitt(e: &ErfassungsEntwurf) -> Element<'_, Message> {
    let titel =
        |name: &'static str, anteil: u16| container(klein(name)).width(Length::FillPortion(anteil));
    let mut c = column![
        row![
            halbfett(tr!("Gebäude und Werte", "Buildings and values"), 16),
            klein(if e.gebaeude.is_empty() {
                tr!(
                    "Gebäude mit Versicherungswert, falls die Quelle sie nennt.",
                    "Buildings with their insured value, if the source names them."
                )
            } else {
                ""
            })
            .width(Length::Fill),
            button(
                row![
                    symbol(pfad::PLUS, 14.0, stil::BLAU),
                    t(tr!("Gebäude hinzufügen", "Add building"))
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([6, 10])
            .style(stil::flach)
            .on_press(Message::ErfGebaeudeNeu),
        ]
        .spacing(14)
        .align_y(Alignment::Center)
    ]
    .spacing(8);
    if e.gebaeude.is_empty() {
        return c.into();
    }
    c = c.push(
        row![
            titel(tr!("Art", "Kind"), GEBAEUDE_SPALTEN[0]),
            titel(tr!("Wert (fl.)", "Value (fl.)"), GEBAEUDE_SPALTEN[1]),
            titel(tr!("Wert neu", "New value"), GEBAEUDE_SPALTEN[2]),
            titel(tr!("Datum oder Jahr", "Date or year"), GEBAEUDE_SPALTEN[3]),
            titel(tr!("Bemerkung", "Remark"), GEBAEUDE_SPALTEN[4]),
            Space::new().width(26),
        ]
        .spacing(8),
    );
    for (i, g) in e.gebaeude.iter().enumerate() {
        c = c.push(gebaeude_zeile(i, g, &e.gebaeude_arten));
    }
    let unklar: Vec<&str> = e
        .gebaeude
        .iter()
        .flat_map(|g| [g.wert.trim(), g.wert_neu.trim()])
        .filter(|w| !w.is_empty() && kern::gebaeude::wert_lesen(w).is_none())
        .collect();
    for w in unklar {
        c = c.push(
            text(trf!(
                "„{w}“ ist keine lesbare Zahl; gespeichert wird der Wortlaut ohne Wert.",
                "“{w}” is not a readable number; the wording is saved without a value."
            ))
            .size(12)
            .font(stil::SANS)
            .style(stil::bernstein),
        );
    }
    c.push(klein(
        tr!("Werte wie in der Quelle, etwa „400“ oder „100 fl.“. „Wert neu“: zweite Schätzung desselben Gebäudes, das Datum gilt dann für sie. Bemerkung etwa die Nebennummer „Nr. 306“.", "Values as in the source, such as “400” or “100 fl.”. “New value”: a second valuation of the same building; the date then belongs to it. Remark: for example the secondary number “Nr. 306”."),
    ))
    .into()
}

/// Die Maske; ersetzt den Inhalt des Workspace, solange sie offen ist.
pub fn maske<'a>(p: &'a ProjektTab, e: &'a ErfassungsEntwurf) -> Element<'a, Message> {
    let wahl: Vec<QuelleWahl> = p
        .quellen
        .iter()
        .map(|q| QuelleWahl {
            id: q.id,
            titel: q.titel.clone(),
        })
        .collect();
    let gewaehlt = wahl.iter().find(|w| Some(w.id) == e.quelle).cloned();
    let quelle = pick_list(wahl, gewaehlt, |w: QuelleWahl| Message::ErfQuelle(w.id))
        .placeholder(tr!("Quelle wählen", "Choose source"))
        .font(stil::SANS)
        .text_size(14)
        .padding([6, 10])
        .style(stil::auswahl)
        .width(Length::Fill);

    let mut kopf = row![
        column![
            halbfett(
                if e.id.is_some() {
                    tr!("Fundstelle bearbeiten", "Edit source entry")
                } else {
                    tr!("Neue Fundstelle anlegen", "Create new source entry")
                },
                22
            ),
            text(tr!("Eine Stelle in einer Quelle und die Personen, die dort genannt sind. Nur eintragen, was in der Quelle steht.", "One place in a source and the persons named there. Only enter what is in the source."))
                .size(13)
                .font(stil::SANS)
                .style(stil::text2),
        ]
        .spacing(4)
        .width(Length::Fill)
    ]
    .align_y(Alignment::Start);
    if e.id.is_some() && !e.aus_pruefen {
        kopf = kopf.push(
            button(t(tr!("Fundstelle löschen", "Delete source entry")))
                .padding([6, 12])
                .style(stil::knopf)
                .on_press(Message::FundstelleLoeschen),
        );
    }

    let wo = row![
        container(beschriftet(tr!("Quelle", "Source"), quelle.into()))
            .width(Length::FillPortion(5)),
        container(beschriftet(
            tr!("Stelle in der Quelle", "Place in the source"),
            eingabe(
                tr!("S. 34 oder Nr. 102", "p. 34 or no. 102"),
                &e.angabe,
                |w| { Message::ErfFeld(ErfFeld::Angabe, w) }
            )
        ))
        .width(Length::FillPortion(3)),
        container(beschriftet(
            tr!("Haus", "House"),
            eingabe(tr!("leer = ohne Haus", "empty = no house"), &e.haus, |w| {
                Message::ErfFeld(ErfFeld::Haus, w)
            })
        ))
        .width(Length::FillPortion(2)),
    ]
    .spacing(12);

    let original = beschriftet(
        tr!(
            "Originaltext (Wortlaut der Stelle, Zeile für Zeile)",
            "Original text (exact wording, line by line)"
        ),
        text_editor(&e.originaltext)
            .on_action(Message::ErfOriginal)
            .font(stil::MONO)
            .size(13)
            .height(130)
            .padding(10)
            .into(),
    );

    let titel =
        |name: &'static str, anteil: u16| container(klein(name)).width(Length::FillPortion(anteil));
    let mut personen = column![
        halbfett(tr!("Genannte Personen", "Persons named"), 16),
        row![
            container(klein(tr!("Folge", "Order"))).width(FOLGE_BREITE),
            titel(tr!("Rolle", "Role"), SPALTEN[0]),
            titel(tr!("Vorname", "First name"), SPALTEN[1]),
            titel(tr!("Nachname", "Last name"), SPALTEN[2]),
            titel(tr!("Beruf", "Occupation"), SPALTEN[3]),
            titel(
                tr!("Zusatz (W., alt, jung …)", "Addition (W., alt, jung …)"),
                SPALTEN[4]
            ),
            titel(tr!("Jahr", "Year"), SPALTEN[5]),
            Space::new().width(26),
        ]
        .spacing(8),
    ]
    .spacing(8);
    for (i, z) in e.zeilen.iter().enumerate() {
        personen = personen.push(personen_zeile(i, z));
    }
    personen = personen
        .push(
            button(
                row![symbol(pfad::PLUS, 14.0, stil::BLAU), t(tr!("Person hinzufügen", "Add person"))]
                    .spacing(6)
                    .align_y(Alignment::Center),
            )
            .padding([6, 10])
            .style(stil::flach)
            .on_press(Message::ErfZeileNeu),
        )
        .push(klein(trf!(
            "Rollen zum Beispiel: {}. Leer bleibt „{}“. Folge: „und“ = gemeinsam mit der Zeile davor, „nun“ = ihr Nachfolger.", "Roles are saved in German, for example: {}. If left empty: “{}”. Order: “and” = together with the line before, “now” = their successor.",
            kern::erfassen::ROLLEN.map(anzeige::rolle_erklaert).join(", "),
            kern::erfassen::ROLLE_STANDARD
        )));

    let bemerkung = beschriftet(
        tr!("Bemerkung", "Remark"),
        eingabe("", &e.bemerkung, |w| {
            Message::ErfFeld(ErfFeld::Bemerkung, w)
        }),
    );

    let mut knoepfe = row![
        Space::new().width(Length::Fill),
        button(t(tr!("Abbrechen", "Cancel")))
            .padding([7, 16])
            .style(stil::knopf)
            .on_press(Message::ErfAbbrechen),
        button(t(tr!("Speichern", "Save")))
            .padding([7, 16])
            .style(if e.pruefbar {
                stil::knopf
            } else {
                stil::knopf_primaer
            })
            .on_press(Message::ErfSpeichern),
    ]
    .spacing(8);
    if e.pruefbar {
        knoepfe = knoepfe.push(
            button(t(tr!(
                "Speichern und als geprüft markieren",
                "Save and mark as reviewed"
            )))
            .padding([7, 16])
            .style(stil::knopf_primaer)
            .on_press(Message::ErfSpeichernGeprueft),
        );
    }

    let karte = container(
        column![
            wo,
            original,
            ui::linie(),
            personen,
            ui::linie(),
            gebaeude_abschnitt(e),
            ui::linie(),
            bemerkung,
        ]
        .spacing(16),
    )
    .padding([18, 20])
    .width(Length::Fill)
    .style(stil::karte);

    let mut spalte = column![kopf].spacing(16).max_width(1180);
    if !e.pruefgruende.is_empty() {
        let mut gruende = column![halbfett(
            if e.aus_lesepult && !e.pruefbar {
                tr!("Offen im Lesepult", "Open in Lesepult")
            } else {
                tr!("Zu prüfen", "Needs review")
            },
            14
        )]
        .spacing(4);
        for g in &e.pruefgruende {
            gruende = gruende.push(
                text(anzeige::pruefgrund(g))
                    .size(13)
                    .font(stil::SANS)
                    .style(stil::bernstein),
            );
        }
        gruende = gruende.push(klein(if e.aus_lesepult && !e.pruefbar {
            tr!("Wird im Lesepult am Foto geklärt; der Vermerk verschwindet danach von selbst.", "Will be settled in Lesepult using the photo; the note then disappears by itself.")
        } else {
            tr!("Im Originaltext nachsehen, was gemeint ist, und unten berichtigen. Nichts ergänzen, was dort nicht steht.", "Check the original text to see what is meant and correct it below. Do not add anything that is not there.")
        }));
        spalte = spalte.push(
            container(gruende)
                .padding([12, 16])
                .width(Length::Fill)
                .style(stil::pruefen_marke),
        );
    }
    if e.aus_lesepult {
        spalte = spalte.push(klein(
            tr!("Aus dem Lesepult. Was du hier änderst, bleibt hier und ändert die Abschrift nicht. Ändert sich dieselbe Angabe später auch im Lesepult, wirst du gefragt.", "From Lesepult. What you change here stays here and does not change the transcription. If the same detail later changes in Lesepult too, you will be asked."),
        ).size(13));
    }
    if !e.lesepult_angaben.is_empty() {
        let mut angaben = column![halbfett(
            tr!(
                "Weitere Angaben aus dem Lesepult",
                "Further details from Lesepult"
            ),
            14
        )]
        .spacing(4);
        for a in &e.lesepult_angaben {
            angaben = angaben.push(
                text(format!("{}: {}", a.name, a.wert))
                    .size(13)
                    .font(stil::SANS),
            );
        }
        spalte = spalte.push(
            container(angaben)
                .padding([12, 16])
                .width(Length::Fill)
                .style(stil::karte),
        );
    }
    // Die Knöpfe stehen fest unter dem Scrollbereich, damit Speichern auch bei vielen
    // Personen und Gebäuden oder in kleinen Fenstern immer erreichbar ist.
    column![
        scrollable(container(spalte.push(karte)).padding([22, 28]))
            .width(Length::Fill)
            .height(Length::Fill),
        ui::linie(),
        container(container(knoepfe).max_width(1180)).padding([10, 28]),
    ]
    .into()
}
