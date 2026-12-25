//! Tabelle importieren: Quelle angeben, Spalten zuordnen, Vorschau mit Prüfgründen, speichern.

use std::path::Path;

use iced::widget::{
    Space, button, column, container, pick_list, row, scrollable, text, text_input,
};
use iced::{Alignment, Element, Length};
use import_tabelle::{Beginn, Spalte, buchstabe};
use kern::NeueQuelle;

use crate::app::{
    App, ImportSchritt, Message, ProjektTab, QuelleEntwurf, QuellenFeld, TabellenImport, Workspace,
};
use crate::stil;
use crate::ui::{self, halbfett, klein, t};

/// So viele Zeilen zeigt die Spaltenzuordnung, so viele Einträge die Vorschau.
const ZEILEN_SICHTBAR: usize = 40;
const EINTRAEGE_SICHTBAR: usize = 60;

/// Liest die Tabelle und öffnet den Assistenten im aktiven Projekt.
pub fn starten(app: &mut App, pfad: &Path) -> Result<(), String> {
    let p = app
        .projekt_mut()
        .ok_or("Bitte zuerst ein Projekt öffnen oder anlegen.")?;
    let tabelle = import_tabelle::lesen(pfad)?;
    let titel = pfad
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let zuordnung = import_tabelle::vorschlag(&tabelle);
    p.erfassung = None;
    p.tabellen_import = Some(TabellenImport {
        pfad: pfad.to_path_buf(),
        tabelle,
        schritt: ImportSchritt::Quelle,
        quelle: QuelleEntwurf {
            neu: true,
            titel,
            ..Default::default()
        },
        zuordnung,
        eintraege: Vec::new(),
        zaehlung: p.zaehlung,
    });
    Ok(())
}

fn jahr(feld: &str, wert: &str) -> Result<Option<i32>, String> {
    let wert = wert.trim();
    if wert.is_empty() {
        return Ok(None);
    }
    wert.parse::<i32>()
        .map(Some)
        .map_err(|_| format!("„{wert}“ ist kein Jahr ({feld}). Bitte eine Zahl wie 1820 eingeben."))
}

fn neue_quelle(e: &QuelleEntwurf) -> Result<NeueQuelle, String> {
    if e.titel.trim().is_empty() {
        return Err("Bitte der Quelle einen Titel geben.".into());
    }
    let leer = |t: &str| Some(t.trim().to_string()).filter(|t| !t.is_empty());
    Ok(NeueQuelle {
        titel: e.titel.trim().to_string(),
        typ: None,
        signatur: leer(&e.signatur),
        archiv: leer(&e.archiv),
        von: jahr("von", &e.von)?,
        bis: jahr("bis", &e.bis)?,
        bearbeitung: leer(&e.bearbeitung),
    })
}

/// Verarbeitet die Nachrichten des Assistenten.
pub fn update(app: &mut App, m: Message) {
    let Some(p) = app.projekt_mut() else { return };
    let regeln = p
        .projekt
        .zuordnungsregeln()
        .unwrap_or_else(|_| kern::Zuordnungsregeln::vorgaben());
    let Some(imp) = p.tabellen_import.as_mut() else {
        return;
    };
    let mut meldung: Option<(String, bool)> = None;
    match m {
        Message::ImpAbbrechen => p.tabellen_import = None,
        Message::ImpQuelleFeld(feld, wert) => {
            let e = &mut imp.quelle;
            *match feld {
                QuellenFeld::Titel => &mut e.titel,
                QuellenFeld::Signatur => &mut e.signatur,
                QuellenFeld::Archiv => &mut e.archiv,
                QuellenFeld::Von => &mut e.von,
                QuellenFeld::Bis => &mut e.bis,
                QuellenFeld::Bearbeitung => &mut e.bearbeitung,
            } = wert;
        }
        Message::ImpSpalte(i, s) => {
            if let Some(ziel) = imp.zuordnung.spalten.get_mut(i) {
                *ziel = s;
            }
        }
        Message::ImpDatenAb(i) => imp.zuordnung.kopf = i.min(imp.tabelle.zeilen.len()),
        Message::ImpBeginn(b) => imp.zuordnung.beginn = b,
        Message::ImpRolle(r) => imp.zuordnung.standard_rolle = r,
        Message::ImpZaehlung(z) => imp.zaehlung = Some(z),
        Message::ImpZurueck => {
            imp.schritt = match imp.schritt {
                ImportSchritt::Vorschau => ImportSchritt::Spalten,
                _ => ImportSchritt::Quelle,
            };
        }
        Message::ImpWeiter => match imp.schritt {
            ImportSchritt::Quelle => match neue_quelle(&imp.quelle) {
                Ok(_) => imp.schritt = ImportSchritt::Spalten,
                Err(e) => meldung = Some((e, true)),
            },
            ImportSchritt::Spalten => {
                match import_tabelle::eintraege_mit(&imp.tabelle, &imp.zuordnung, &regeln) {
                    Ok(e) if e.is_empty() => {
                        meldung = Some(("Die Tabelle ergibt keine Einträge.".into(), true));
                    }
                    Ok(e) => {
                        imp.eintraege = e;
                        imp.schritt = ImportSchritt::Vorschau;
                    }
                    Err(e) => meldung = Some((e, true)),
                }
            }
            ImportSchritt::Vorschau => {}
        },
        Message::ImpImportieren => {
            meldung = Some(importieren(p).unwrap_or_else(|e| (e, true)));
        }
        _ => {}
    }
    if let Some((text, fehler)) = meldung {
        app.melden(text, fehler);
    }
}

fn importieren(p: &mut ProjektTab) -> Result<(String, bool), String> {
    let imp = p.tabellen_import.as_ref().ok_or("Kein Import offen.")?;
    let quelle = neue_quelle(&imp.quelle)?;
    let zaehlung = imp.zaehlung;
    let eintraege = if imp.eintraege.is_empty() {
        let regeln = p.projekt.zuordnungsregeln().map_err(|e| e.to_string())?;
        import_tabelle::eintraege_mit(&imp.tabelle, &imp.zuordnung, &regeln)?
    } else {
        imp.eintraege.clone()
    };
    let z = p.aendern("Tabelle importieren", |pr| {
        import_tabelle::speichern(pr, &quelle, zaehlung, &eintraege)
    })?;
    p.tabellen_import = None;
    p.workspace = Workspace::Quellen;
    p.quelle_gewaehlt = Some(z.quelle);
    p.quelle_entwurf = None;
    p.fundstellen_nur_pruefen = false;
    p.neu_laden().map_err(|e| e.to_string())?;
    Ok((
        format!(
            "Importiert: {} Fundstellen, {} Personen, {} Häuser{}. {} Fundstellen sind zu prüfen.",
            z.fundstellen,
            z.personen,
            z.haeuser,
            if z.gebaeude > 0 {
                format!(", {} Gebäudewerte", z.gebaeude)
            } else {
                String::new()
            },
            z.pruefen
        ),
        false,
    ))
}

// ---------- Ansicht ----------

/// „Gebäude: Wohnhaus 400 fl., Scheuer 1.200 → 1.500 (3. März 1852)“ für die Vorschau.
fn gebaeude_zeile(gebaeude: &[kern::ErfasstesGebaeude]) -> String {
    let teile: Vec<String> = gebaeude
        .iter()
        .map(|g| {
            let mut s = g.art.clone();
            if !g.wert.is_empty() {
                s.push_str(&format!(" {}", g.wert));
            }
            if !g.wert_neu.is_empty() {
                s.push_str(&format!(" → {}", g.wert_neu));
            }
            if !g.datum.is_empty() {
                s.push_str(&format!(" ({})", g.datum));
            }
            s
        })
        .collect();
    format!("Gebäude: {}", teile.join(", "))
}

fn schritte(aktuell: ImportSchritt) -> Element<'static, Message> {
    let nummer = |n: usize| match aktuell {
        ImportSchritt::Quelle => n.cmp(&2),
        ImportSchritt::Spalten => n.cmp(&3),
        ImportSchritt::Vorschau => n.cmp(&4),
    };
    let mut zeile = row![].spacing(18).align_y(Alignment::Center);
    for (i, name) in ["Datei", "Quelle", "Spalten", "Vorschau und Prüfgründe"]
        .into_iter()
        .enumerate()
    {
        let lage = nummer(i + 1);
        let fertig = lage == std::cmp::Ordering::Less;
        let jetzt = lage == std::cmp::Ordering::Equal;
        let kreis = container(
            text((i + 1).to_string())
                .size(12)
                .font(stil::SANS_HALBFETT)
                .style(move |_| text::Style {
                    color: Some(if fertig { stil::FLAECHE } else { stil::TEXT2 }),
                }),
        )
        .center_x(22)
        .center_y(22)
        .style(move |_| iced::widget::container::Style {
            background: fertig.then_some(stil::BLAU.into()),
            border: stil::rand(
                if fertig || jetzt {
                    stil::BLAU
                } else {
                    stil::RAND
                },
                if jetzt { 2.0 } else { 1.0 },
                11.0,
            ),
            ..Default::default()
        });
        let beschriftung = text(name)
            .size(13)
            .font(if jetzt {
                stil::SANS_HALBFETT
            } else {
                stil::SANS
            })
            .style(move |_| text::Style {
                color: Some(if jetzt { stil::TINTE } else { stil::GEDAEMPFT }),
            });
        zeile = zeile.push(
            row![kreis, beschriftung]
                .spacing(8)
                .align_y(Alignment::Center),
        );
    }
    zeile.into()
}

fn feld<'a>(name: &'a str, wert: &'a str, f: QuellenFeld) -> Element<'a, Message> {
    column![
        klein(name),
        text_input("", wert)
            .on_input(move |w| Message::ImpQuelleFeld(f, w))
            .on_submit(Message::ImpWeiter)
            .font(stil::SANS)
            .size(14)
            .padding([6, 10])
            .style(stil::feld),
    ]
    .spacing(3)
    .width(Length::Fill)
    .into()
}

fn knoepfe<'a>(zurueck: bool, weiter: &'a str, nachricht: Message) -> Element<'a, Message> {
    let mut r = row![Space::new().width(Length::Fill)].spacing(10);
    if zurueck {
        r = r.push(
            button(t("Zurück"))
                .padding([7, 16])
                .style(stil::knopf)
                .on_press(Message::ImpZurueck),
        );
    }
    r.push(
        button(t(weiter))
            .padding([7, 16])
            .style(stil::knopf_primaer)
            .on_press(nachricht),
    )
    .into()
}

fn quelle_schritt<'a>(p: &'a ProjektTab, imp: &'a TabellenImport) -> Element<'a, Message> {
    let e = &imp.quelle;
    let zaehlung: Element<'a, Message> = if p.zaehlungen.len() > 1 {
        let liste = crate::zaehlungen::wahl(&p.zaehlungen);
        let gewaehlt = liste.iter().find(|w| Some(w.id) == imp.zaehlung).cloned();
        column![
            klein("Zählung der Hausnummern in dieser Tabelle"),
            pick_list(liste, gewaehlt, |w: crate::zaehlungen::ZaehlungWahl| {
                Message::ImpZaehlung(w.id)
            })
            .font(stil::SANS)
            .text_size(14)
            .padding([6, 10])
            .style(stil::auswahl),
        ]
        .spacing(3)
        .into()
    } else {
        Space::new().into()
    };
    column![
        container(
            column![
                halbfett("Quelle", 16),
                text("Die Tabelle wird eine neue Quelle; jeder Eintrag darin eine Fundstelle.")
                    .size(13)
                    .font(stil::SANS)
                    .style(stil::text2),
                row![
                    feld("Titel", &e.titel, QuellenFeld::Titel),
                    feld("Signatur", &e.signatur, QuellenFeld::Signatur),
                    feld("Archiv", &e.archiv, QuellenFeld::Archiv)
                ]
                .spacing(12),
                row![
                    feld("Von", &e.von, QuellenFeld::Von),
                    feld("Bis", &e.bis, QuellenFeld::Bis),
                    feld("Bearbeitung", &e.bearbeitung, QuellenFeld::Bearbeitung)
                ]
                .spacing(12),
                zaehlung,
            ]
            .spacing(12),
        )
        .padding([16, 18])
        .width(Length::Fill)
        .style(stil::karte),
        knoepfe(false, "Weiter", Message::ImpWeiter),
    ]
    .spacing(16)
    .into()
}

/// Beginnt in dieser Zeile ein neuer Eintrag (für die Markierung in der Tabelle)?
fn beginnt(imp: &TabellenImport, i: usize) -> bool {
    let z = &imp.zuordnung;
    if i < z.kopf {
        return false;
    }
    imp.tabelle
        .zeilen
        .get(i)
        .is_some_and(|zeile| import_tabelle::neuer_eintrag(z, zeile))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BeginnWahl(Beginn);

impl std::fmt::Display for BeginnWahl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self.0 {
            Beginn::JedeZeile => "jeder Zeile",
            Beginn::Hausnummer => "einer Zeile mit Hausnummer",
        })
    }
}

/// Eine Zeile in der Auswahl „Daten ab Zeile“: Index und Zeilennummer der Tabelle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ZeilenWahl(usize, u32);

impl std::fmt::Display for ZeilenWahl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.1)
    }
}

const SPALTENBREITE: f32 = 190.0;
const NUMMERBREITE: f32 = 56.0;

fn spalten_schritt(imp: &TabellenImport) -> Element<'_, Message> {
    let z = &imp.zuordnung;
    let n = imp.tabelle.spalten();
    let einstellungen = row![
        halbfett("Was steht in welcher Spalte?", 17).width(Length::Fill),
        row![
            t("Daten ab Zeile"),
            pick_list(
                imp.tabelle
                    .zeilen
                    .iter()
                    .take(20)
                    .enumerate()
                    .map(|(i, z)| ZeilenWahl(i, z.nr))
                    .collect::<Vec<_>>(),
                imp.tabelle
                    .zeilen
                    .get(z.kopf)
                    .map(|zeile| ZeilenWahl(z.kopf, zeile.nr)),
                |w| Message::ImpDatenAb(w.0)
            )
            .font(stil::SANS)
            .text_size(13)
            .padding([5, 8])
            .style(stil::auswahl),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        row![
            t("Ein Eintrag beginnt bei"),
            pick_list(
                [
                    BeginnWahl(Beginn::JedeZeile),
                    BeginnWahl(Beginn::Hausnummer)
                ],
                Some(BeginnWahl(z.beginn)),
                |w| Message::ImpBeginn(w.0)
            )
            .font(stil::SANS)
            .text_size(13)
            .padding([5, 8])
            .style(stil::auswahl),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        row![
            t("Rolle ohne Angabe"),
            text_input(import_tabelle::STANDARD_ROLLE, &z.standard_rolle)
                .on_input(Message::ImpRolle)
                .font(stil::SANS)
                .size(13)
                .padding([5, 8])
                .width(140)
                .style(stil::feld),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(18)
    .align_y(Alignment::Center);

    // Kopf: Bedeutung je Spalte, darunter die Buchstaben
    let mut wahl = row![Space::new().width(NUMMERBREITE)].spacing(0);
    let mut buchstaben = row![
        container(klein("Zeile"))
            .width(NUMMERBREITE)
            .padding([4, 8])
    ];
    for i in 0..n {
        let aktuell = z.spalten.get(i).copied().unwrap_or(Spalte::Ohne);
        wahl = wahl.push(
            container(
                pick_list(Spalte::ALLE, Some(aktuell), move |s| {
                    Message::ImpSpalte(i, s)
                })
                .font(stil::SANS)
                .text_size(13)
                .padding([5, 8])
                .width(Length::Fill)
                .style(stil::auswahl),
            )
            .width(SPALTENBREITE)
            .padding([6, 6]),
        );
        buchstaben = buchstaben.push(
            container(text(buchstabe(i)).size(12).font(stil::SANS_HALBFETT))
                .width(SPALTENBREITE)
                .padding([4, 10]),
        );
    }
    let mut tabelle = column![wahl, buchstaben, ui::linie()];
    for (i, zeile) in imp.tabelle.zeilen.iter().take(ZEILEN_SICHTBAR).enumerate() {
        let kopf = i < z.kopf;
        let neu = beginnt(imp, i);
        let mut r = row![
            container(
                text(zeile.nr.to_string())
                    .size(12)
                    .font(stil::MONO)
                    .style(stil::gedaempft)
            )
            .width(NUMMERBREITE)
            .padding([5, 8])
            .align_right(NUMMERBREITE)
        ];
        for s in 0..n {
            r = r.push(
                container(
                    text(zeile.text(s).to_string())
                        .size(12.5)
                        .font(if kopf {
                            stil::SANS_HALBFETT
                        } else {
                            stil::MONO
                        })
                        .wrapping(text::Wrapping::None),
                )
                .width(SPALTENBREITE)
                .clip(true)
                .padding([5, 10]),
            );
        }
        // Trennlinie über der Zeile: blau, wenn mit ihr ein Eintrag beginnt
        if i > 0 {
            tabelle = tabelle.push(if neu {
                container(Space::new().height(0))
                    .width(Length::Fixed(NUMMERBREITE + SPALTENBREITE * n as f32))
                    .height(2)
                    .style(|_| iced::widget::container::Style {
                        background: Some(stil::BLAU.into()),
                        ..Default::default()
                    })
                    .into()
            } else {
                ui::linie()
            });
        }
        tabelle = tabelle.push(container(r).style(move |_| iced::widget::container::Style {
            background: kopf.then_some(stil::LEISTE.into()),
            ..Default::default()
        }));
    }
    tabelle = tabelle.push(ui::linie());
    let rest = imp.tabelle.zeilen.len().saturating_sub(ZEILEN_SICHTBAR);
    let tabelle = container(
        scrollable(tabelle)
            .direction(scrollable::Direction::Both {
                vertical: scrollable::Scrollbar::default(),
                horizontal: scrollable::Scrollbar::default(),
            })
            .height(Length::Fill),
    )
    .style(stil::karte)
    .width(Length::Fill)
    .height(Length::Fill);
    let mut hinweis = String::from("Die blaue Linie zeigt, wo ein neuer Eintrag beginnt.");
    if rest > 0 {
        hinweis.push_str(&format!(
            " Gezeigt sind die ersten {ZEILEN_SICHTBAR} Zeilen; importiert werden alle {}.",
            imp.tabelle.zeilen.len()
        ));
    }
    column![
        klein(format!("Quelle: {}", imp.quelle.titel.trim())),
        einstellungen,
        tabelle,
        klein(hinweis),
        knoepfe(true, "Weiter zur Vorschau", Message::ImpWeiter),
    ]
    .spacing(12)
    .into()
}

fn vorschau_schritt(imp: &TabellenImport) -> Element<'_, Message> {
    let e = &imp.eintraege;
    let nennungen: usize = e.iter().map(|e| e.nennungen.len()).sum();
    let gebaeude: usize = e.iter().map(|e| e.gebaeude.len()).sum();
    let pruefen = e.iter().filter(|e| !e.pruefgruende.is_empty()).count();
    let mut haeuser: Vec<&str> = e.iter().filter_map(|e| e.haus.as_deref()).collect();
    haeuser.sort_unstable();
    haeuser.dedup();
    let zahl = |n: usize, wort: &'static str| -> Element<'_, Message> {
        column![halbfett(n.to_string(), 22), klein(wort)]
            .spacing(2)
            .into()
    };
    let mut kopf = row![
        zahl(e.len(), "Fundstellen"),
        zahl(nennungen, "Personen-Nennungen"),
        zahl(haeuser.len(), "Häuser"),
    ]
    .spacing(36);
    if gebaeude > 0 {
        kopf = kopf.push(zahl(gebaeude, "Gebäude"));
    }
    let kopf = kopf.push(zahl(pruefen, "zu prüfen"));

    // zuerst die Einträge mit Prüfgründen, damit sie nicht untergehen
    let mut reihenfolge: Vec<&import_tabelle::Eintrag> = e.iter().collect();
    reihenfolge.sort_by_key(|e| e.pruefgruende.is_empty());
    let mut liste = column![].spacing(0);
    for eintrag in reihenfolge.into_iter().take(EINTRAEGE_SICHTBAR) {
        let wo = match &eintrag.haus {
            Some(nr) => format!("{}, Haus {nr}", eintrag.stelle),
            None => eintrag.stelle.clone(),
        };
        let namen: Vec<String> = eintrag
            .nennungen
            .iter()
            .map(|n| {
                let mut s = format!(
                    "{}: {}",
                    n.rolle,
                    format!("{} {}", n.vorname, n.nachname).trim()
                );
                if let Some(b) = &n.beruf {
                    s.push_str(&format!(", {b}"));
                }
                if let Some(j) = n.jahr {
                    s.push_str(&format!(" ({j})"));
                }
                s
            })
            .collect();
        let mut spalte = column![
            row![
                halbfett(wo, 14).width(Length::Fill),
                klein(if eintrag.zeilen.0 == eintrag.zeilen.1 {
                    format!("Zeile {}", eintrag.zeilen.0)
                } else {
                    format!("Zeilen {}–{}", eintrag.zeilen.0, eintrag.zeilen.1)
                })
            ],
            text(if namen.is_empty() {
                "keine Person".to_string()
            } else {
                namen.join(" · ")
            })
            .size(13)
            .font(stil::SANS)
            .style(stil::text2),
        ]
        .spacing(3);
        if !eintrag.gebaeude.is_empty() {
            spalte = spalte.push(
                text(gebaeude_zeile(&eintrag.gebaeude))
                    .size(13)
                    .font(stil::SANS)
                    .style(stil::gedaempft),
            );
        }
        for g in &eintrag.pruefgruende {
            spalte = spalte.push(
                text(g.clone())
                    .size(12)
                    .font(stil::SANS)
                    .style(stil::bernstein),
            );
        }
        liste = liste
            .push(container(spalte).padding([10, 16]))
            .push(ui::linie());
    }
    let rest = e.len().saturating_sub(EINTRAEGE_SICHTBAR);
    let mut unten = column![
        container(scrollable(liste).height(Length::Fill))
            .style(stil::karte)
            .width(Length::Fill)
            .height(Length::Fill)
    ]
    .spacing(8)
    .height(Length::Fill);
    if rest > 0 {
        unten = unten.push(klein(format!(
            "Gezeigt sind {EINTRAEGE_SICHTBAR} von {} Einträgen, die mit Prüfgründen zuerst.",
            e.len()
        )));
    }
    column![
        klein(format!("Quelle: {}", imp.quelle.titel.trim())),
        kopf,
        unten,
        klein("Einträge mit Prüfgründen werden importiert und stehen danach unter Prüfen. Nichts wird geraten."),
        knoepfe(true, "Importieren", Message::ImpImportieren),
    ]
    .spacing(14)
    .into()
}

/// Der Assistent; ersetzt den Inhalt des Workspace, solange er offen ist.
pub fn ansicht<'a>(p: &'a ProjektTab, imp: &'a TabellenImport) -> Element<'a, Message> {
    let datei = imp
        .pfad
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let kopf = container(
        row![
            column![
                halbfett("Tabelle importieren", 22),
                klein(format!(
                    "{datei}, {} Zeilen mit Inhalt",
                    imp.tabelle.zeilen.len()
                )),
                klein(format!("Neue Quelle im Projekt „{}“", p.name)),
            ]
            .spacing(2)
            .width(Length::Fill),
            schritte(imp.schritt),
            button(t("Abbrechen"))
                .padding([6, 12])
                .style(stil::knopf)
                .on_press(Message::ImpAbbrechen),
        ]
        .spacing(28)
        .align_y(Alignment::Center),
    )
    .padding([16, 24])
    .width(Length::Fill)
    .style(stil::weiss);
    let inhalt = match imp.schritt {
        ImportSchritt::Quelle => quelle_schritt(p, imp),
        ImportSchritt::Spalten => spalten_schritt(imp),
        ImportSchritt::Vorschau => vorschau_schritt(imp),
    };
    column![
        kopf,
        ui::linie(),
        // Tabelle und Liste füllen den Platz, die Knöpfe bleiben unten sichtbar
        container(container(inhalt).max_width(1180).height(Length::Fill))
            .padding([18, 24])
            .center_x(Length::Fill)
            .height(Length::Fill)
    ]
    .into()
}
