//! Beim Bearbeiten: links der Plan als Liste, rechts die Angaben, oben die Werkzeuge.

use iced::widget::{button, column, container, row, scrollable, text, text_input};
use iced::{Alignment, Element, Length, Padding};
use kern::{FlaechenArt, PlanAnsicht, PlanFlaeche, Zeichnung, ZeichnungArt};

use super::{Ding, Ebene, Nachricht, Werkzeug, ebene};
use crate::app::{Message, ProjektTab};
use crate::stil;
use crate::ui::{self, halbfett, klein, pfad, symbol, t};

const AUGE: &str =
    r#"<path d="M2 12s4-6 10-6 10 6 10 6-4 6-10 6S2 12 2 12z"/><circle cx="12" cy="12" r="2.6"/>"#;
const AUGE_ZU: &str = r#"<path d="M4 5l16 14M9.5 6.4A11 11 0 0 1 12 6c6 0 10 6 10 6a17 17 0 0 1-3.4 3.7M6.3 8A17 17 0 0 0 2 12s4 6 10 6a10 10 0 0 0 3.6-.7"/>"#;
const ZEIGER: &str = r#"<path d="M6 3l12 10-5.5.6 3 6-2.4 1.2-3-6L6 18.5z"/>"#;
const GRUND: &str = r#"<path d="M6 6h13l-2 12H5z"/><circle cx="6" cy="6" r="1.6"/><circle cx="19" cy="6" r="1.6"/><circle cx="17" cy="18" r="1.6"/><circle cx="5" cy="18" r="1.6"/>"#;
const STRASSE: &str = r#"<path d="M8 4 4 20M16 4l4 16M12 5v3M12 11v3M12 17v3"/>"#;

/// Höhe einer Zeile der Liste; fest, damit sich zum Gewählten rollen lässt.
const ZEILE: f32 = 28.0;

pub fn liste_id() -> iced::widget::Id {
    iced::widget::Id::new("plan-liste")
}

enum Zeile {
    Gruppe(Ebene, usize),
    Teil(Ding, String),
}

fn flaechenname(f: &PlanFlaeche) -> String {
    let nr = f.nr.as_ref().or(f.beschriftung.as_ref());
    match (nr, &f.name) {
        (Some(nr), Some(name)) if nr != name => format!("{nr} · {name}"),
        (Some(n), _) | (None, Some(n)) => n.clone(),
        (None, None) => match f.art {
            FlaechenArt::Wasser => tr!("Wasser ohne Namen", "Water without a name"),
            FlaechenArt::Strasse => tr!("Straße ohne Namen", "Street without a name"),
            _ => tr!("Gebäude ohne Nummer", "Building without a number"),
        }
        .into(),
    }
}

fn zeichnungsname(z: &Zeichnung) -> String {
    let haeuser = super::nummern(z);
    match (z.art, haeuser.is_empty(), &z.name) {
        (ZeichnungArt::Strasse, _, Some(n)) => n.clone(),
        (ZeichnungArt::Strasse, _, None) => {
            tr!("Straße ohne Namen", "Street without a name").into()
        }
        (_, true, Some(n)) => n.clone(),
        (_, true, None) => tr!("Grundstück ohne Haus", "Plot without a house").into(),
        (_, false, Some(n)) => trf!("zu {haeuser} · {n}", "of {haeuser} · {n}"),
        (_, false, None) => trf!("zu {haeuser}", "of {haeuser}"),
    }
}

fn zeilen(p: &ProjektTab, a: &PlanAnsicht) -> Vec<Zeile> {
    let z = &p.zeichnen;
    let sortierung = kern::hausnummer::sortierung;
    let mut aus = Vec::new();
    for e in [
        Ebene::Haeuser,
        Ebene::Grundstuecke,
        Ebene::Strassen,
        Ebene::Wasser,
    ] {
        // Nummer zum Sortieren; ohne Nummer ans Ende
        let mut teile: Vec<(Option<&str>, String, Ding)> = a
            .flaechen
            .iter()
            .filter(|f| Ebene::von(f.art) == e)
            .map(|f| {
                let nr = f.nr.as_deref().or(f.beschriftung.as_deref());
                (nr, flaechenname(f), Ding::Flaeche(f.id))
            })
            .chain(
                a.zeichnungen
                    .iter()
                    .filter(|x| Ebene::der_zeichnung(x.art) == e)
                    .map(|x| {
                        let nr = x.haeuser.first().map(|h| h.1.as_str());
                        (nr, zeichnungsname(x), Ding::Zeichnung(x.id))
                    }),
            )
            .collect();
        aus.push(Zeile::Gruppe(e, teile.len()));
        if !z.gruppen.contains(&e) {
            continue;
        }
        teile.sort_by(|a, b| {
            let s = |n: Option<&str>| n.map_or(f64::MAX, sortierung);
            s(a.0).total_cmp(&s(b.0)).then_with(|| a.1.cmp(&b.1))
        });
        aus.extend(teile.into_iter().map(|(_, name, d)| Zeile::Teil(d, name)));
    }
    if a.bild {
        aus.push(Zeile::Gruppe(Ebene::Bild, 0));
    }
    aus
}

/// Wo die gewählte Zeile in der Liste steht, in Bildpunkten.
pub fn stelle_der_wahl(p: &ProjektTab) -> Option<f32> {
    let wahl = p.zeichnen.wahl?;
    let i = zeilen(p, p.plan.as_ref()?)
        .iter()
        .position(|z| matches!(z, Zeile::Teil(d, _) if *d == wahl))?;
    Some(i as f32 * ZEILE)
}

fn gruppe(p: &ProjektTab, e: Ebene, zahl: usize) -> Element<'_, Message> {
    let (bild, name) = match e {
        Ebene::Haeuser => (pfad::HAUS, tr!("Häuser", "Houses")),
        Ebene::Grundstuecke => (GRUND, tr!("Grundstücke", "Plots")),
        Ebene::Strassen => (STRASSE, tr!("Straßen", "Streets")),
        Ebene::Wasser => (gestalt::symbole::WELLE, tr!("Wasser", "Water")),
        Ebene::Bild => (pfad::GANZ, tr!("Bild des Scans", "Scanned image")),
    };
    let z = &p.zeichnen;
    let an = z.zeigt(e);
    let pfeil = if z.gruppen.contains(&e) {
        pfad::UNTEN
    } else {
        pfad::WEITER
    };
    let klappbar = zahl > 0;
    let kopf = button(
        row![
            symbol(
                pfeil,
                12.0,
                if klappbar {
                    stil::TEXT2
                } else {
                    iced::Color::TRANSPARENT
                }
            ),
            symbol(bild, 16.0, stil::TEXT2),
            t(name).width(Length::Fill),
            (e != Ebene::Bild).then(|| klein(zahl.to_string())),
        ]
        .spacing(7)
        .align_y(Alignment::Center)
        .height(Length::Fill),
    )
    .padding([0, 4])
    .height(ZEILE)
    .width(Length::Fill)
    .style(stil::flach)
    .on_press_maybe(klappbar.then(|| Nachricht::Gruppe(e).into()));
    let auge = ui::hinweis(
        button(symbol(
            if an { AUGE } else { AUGE_ZU },
            16.0,
            if an { stil::TEXT2 } else { stil::GEDAEMPFT },
        ))
        .padding([5, 6])
        .style(stil::flach)
        .on_press(Nachricht::Auge(e).into()),
        if an {
            tr!("Auf der Karte ausblenden", "Hide on the map")
        } else {
            tr!("Wieder zeigen", "Show again")
        },
    );
    row![kopf, auge]
        .height(ZEILE)
        .align_y(Alignment::Center)
        .into()
}

/// Name über einem Feld.
fn feldname(name: &str) -> text::Text<'_> {
    text(name).size(13).font(stil::SANS)
}

fn feld<'a>(
    name: &'a str,
    platzhalter: &'a str,
    wert: &'a str,
    nachricht: fn(String) -> Nachricht,
) -> Element<'a, Message> {
    column![
        feldname(name),
        eingabe(platzhalter, wert, nachricht).on_submit(Nachricht::Speichern.into()),
    ]
    .spacing(3)
    .width(Length::Fill)
    .into()
}

fn eingabe<'a>(
    platzhalter: &'a str,
    wert: &'a str,
    nachricht: fn(String) -> Nachricht,
) -> text_input::TextInput<'a, Message> {
    text_input(platzhalter, wert)
        .on_input(move |t| nachricht(t).into())
        .font(stil::SANS)
        .size(14)
        .padding([6, 10])
        .style(stil::feld)
}

/// „Stand im Jahr“, in beiden Ansichten der Karte.
pub fn stand_im_jahr(p: &ProjektTab) -> Element<'_, Message> {
    ui::hinweis(
        row![
            t(tr!("Stand im Jahr", "As of the year")).width(Length::Fill),
            eingabe(tr!("alle", "all"), &p.zeichnen.jahr, Nachricht::Jahr).width(90),
        ]
        .align_y(Alignment::Center),
        tr!(
            "Zeigt nur Grundstücke und Straßen, die es in diesem Jahr gab.",
            "Shows only plots and streets that existed in that year."
        ),
    )
}

fn leiste<'a>(inhalt: iced::widget::Column<'a, Message>) -> Element<'a, Message> {
    container(inhalt.height(Length::Fill))
        .padding([14, 14])
        .width(Length::Fill)
        .height(Length::Fill)
        .style(stil::weiss)
        .into()
}

/// Linke Leiste: alles auf der Karte.
pub fn plan<'a>(p: &'a ProjektTab, a: &'a PlanAnsicht) -> Element<'a, Message> {
    let mut liste = column![];
    for z in zeilen(p, a) {
        liste = liste.push(match z {
            Zeile::Gruppe(e, zahl) => gruppe(p, e, zahl),
            Zeile::Teil(d, name) => button(
                container(
                    text(name)
                        .size(13.5)
                        .font(stil::SANS)
                        .wrapping(text::Wrapping::None),
                )
                .center_y(Length::Fill)
                .clip(true),
            )
            .padding(Padding::ZERO.left(42))
            .height(ZEILE)
            .width(Length::Fill)
            .style(stil::zeile(p.zeichnen.wahl == Some(d)))
            .on_press(Nachricht::Waehlen(d).into())
            .into(),
        });
    }
    let fehlt = p.fehlt_auf_der_karte();
    let mut unten = column![liste].spacing(14);
    if !fehlt.is_empty() {
        unten = unten.push(ui::linie()).push(crate::karte::fehlt_liste(p));
    }
    leiste(
        column![
            crate::karte::planname(a),
            ui::linie(),
            scrollable(container(unten).padding(Padding::ZERO.right(12)))
                .id(liste_id())
                .height(Length::Fill)
                .width(Length::Fill),
            ui::linie(),
            stand_im_jahr(p),
        ]
        .spacing(12),
    )
}

fn knopf<'a>(name: &'a str, n: Option<Nachricht>) -> Element<'a, Message> {
    button(t(name))
        .padding([6, 12])
        .style(stil::knopf)
        .on_press_maybe(n.map(Message::from))
        .into()
}

fn rot<'a>(name: &'a str, n: Nachricht) -> Element<'a, Message> {
    button(t(name).color(stil::ROT))
        .padding([6, 12])
        .style(stil::knopf)
        .on_press(n.into())
        .into()
}

fn primaer<'a>(name: &'a str, n: Nachricht) -> Element<'a, Message> {
    button(t(name))
        .padding([6, 14])
        .style(stil::knopf_primaer)
        .on_press(n.into())
        .into()
}

/// Die Werkzeuge in der Werkzeugleiste.
pub(crate) fn werkzeuge(p: &ProjektTab) -> Vec<crate::shell::Teil<'_>> {
    let eins = |w: Werkzeug, bild, name, hinweis| {
        let an = p.karte_setzen.is_none() && p.zeichnen.werkzeug == w;
        crate::shell::Teil::Werkzeug(bild, name, hinweis, an, Nachricht::Werkzeug(w).into())
    };
    let ecken = tr!(
        "Ecken anklicken, zum Schluss wieder die erste",
        "Click the corners, then the first one again"
    );
    vec![
        eins(
            Werkzeug::Aendern,
            ZEIGER,
            tr!("Ändern", "Edit"),
            tr!(
                "Anklicken, was sich ändern soll",
                "Click what you want to change"
            ),
        ),
        eins(Werkzeug::Haus, pfad::HAUS, tr!("Haus", "House"), ecken),
        eins(
            Werkzeug::Grundstueck,
            GRUND,
            tr!("Grundstück", "Plot"),
            ecken,
        ),
        eins(
            Werkzeug::Strasse,
            STRASSE,
            tr!("Straße", "Street"),
            tr!(
                "Die Mitte entlang klicken, zum Schluss zweimal auf den letzten Punkt",
                "Click along the middle, then twice on the last point"
            ),
        ),
    ]
}

fn zahl(b: f64) -> String {
    let s = if b < 10.0 {
        format!("{b:.1}")
    } else {
        format!("{b:.0}")
    };
    if sprache::aktuell() == sprache::Sprache::Deutsch {
        s.replace('.', ",")
    } else {
        s
    }
}

fn breite(name: &str, wert: String) -> Element<'_, Message> {
    let k = |s, f| {
        button(t(s).align_x(Alignment::Center).width(Length::Fill))
            .padding([5, 0])
            .width(34)
            .style(stil::knopf)
            .on_press(Message::from(Nachricht::Breite(f)))
    };
    column![
        feldname(name),
        row![
            k("−", 1.0 / 1.1),
            t(wert).width(Length::Fill).align_x(Alignment::Center),
            k("+", 1.1),
        ]
        .align_y(Alignment::Center),
    ]
    .spacing(3)
    .into()
}

fn jahre(p: &ProjektTab) -> Element<'_, Message> {
    let f = &p.zeichnen.felder;
    let leer = tr!("leer", "empty");
    row![
        feld(tr!("seit Jahr", "from year"), leer, &f.von, Nachricht::Von),
        feld(tr!("bis Jahr", "until year"), leer, &f.bis, Nachricht::Bis),
    ]
    .spacing(10)
    .into()
}

fn haeuser_feld(p: &ProjektTab) -> Element<'_, Message> {
    feld(
        tr!("Gehört zu Haus", "Belongs to house"),
        tr!("etwa 57 oder 55, 55 ½", "e.g. 57 or 55, 55 ½"),
        &p.zeichnen.felder.haeuser,
        Nachricht::Haeuser,
    )
}

fn nummer_feld(p: &ProjektTab) -> Element<'_, Message> {
    feld(
        tr!("Hausnummer", "House number"),
        tr!("etwa 101 ½", "e.g. 101 ½"),
        &p.zeichnen.felder.haeuser,
        Nachricht::Haeuser,
    )
}

fn grundname_feld(p: &ProjektTab) -> Element<'_, Message> {
    feld(
        tr!("Name oder Flurnummer", "Name or parcel number"),
        "",
        &p.zeichnen.felder.name,
        Nachricht::Name,
    )
}

pub fn strassenname_id() -> iced::widget::Id {
    iced::widget::Id::new("strassenname")
}

fn strassenname_feld(p: &ProjektTab) -> Element<'_, Message> {
    column![
        feldname(tr!("Name", "Name")),
        eingabe(
            tr!("etwa Kirchgasse", "e.g. Church Lane"),
            &p.zeichnen.felder.name,
            Nachricht::Name,
        )
        .id(strassenname_id())
        .on_submit(Nachricht::Speichern.into()),
    ]
    .spacing(3)
    .into()
}

/// Angaben zum neu Gezeichneten.
fn neu(p: &ProjektTab) -> iced::widget::Column<'_, Message> {
    let z = &p.zeichnen;
    let strasse = z.werkzeug == Werkzeug::Strasse;
    let titel = match z.werkzeug {
        Werkzeug::Haus => tr!("Haus zeichnen", "Draw house"),
        Werkzeug::Strasse => tr!("Straße zeichnen", "Draw street"),
        _ => tr!("Grundstück zeichnen", "Draw plot"),
    };
    let mut c = column![halbfett(titel, 15)].spacing(11);
    if !z.fertig {
        if strasse {
            c = c
                .push(strassenname_feld(p))
                .push(jahre(p))
                .push(ui::hinweis(
                    breite(tr!("Breite", "Width"), zahl(z.breite)),
                    tr!(
                        "Auf der Karte: Umschalt und Mausrad",
                        "On the map: Shift and mouse wheel"
                    ),
                ));
        }
        if !z.entwurf.is_empty() {
            let genug = z.entwurf.len() >= if strasse { 2 } else { 3 };
            c = c.push(
                row![
                    knopf(tr!("Fertig", "Done"), genug.then_some(Nachricht::Fertig)),
                    knopf(tr!("Abbrechen", "Cancel"), Some(Nachricht::Verwerfen)),
                ]
                .spacing(8),
            );
        }
        return c;
    }
    c = match z.werkzeug {
        Werkzeug::Haus => c.push(nummer_feld(p)),
        Werkzeug::Strasse => c.push(strassenname_feld(p)).push(jahre(p)),
        _ => c
            .push(haeuser_feld(p))
            .push(grundname_feld(p))
            .push(jahre(p)),
    };
    c.push(
        row![
            primaer(tr!("Speichern", "Save"), Nachricht::Speichern),
            knopf(tr!("Verwerfen", "Discard"), Some(Nachricht::Verwerfen)),
        ]
        .spacing(8),
    )
}

/// Angaben zum Gewählten.
fn gewaehlt<'a>(
    p: &'a ProjektTab,
    a: &'a PlanAnsicht,
    d: Ding,
) -> iced::widget::Column<'a, Message> {
    let z = &p.zeichnen;
    let e = ebene(a, d);
    let titel = match e {
        Some(Ebene::Grundstuecke) => tr!("Grundstück ändern", "Edit plot"),
        Some(Ebene::Strassen) => tr!("Straße ändern", "Edit street"),
        Some(Ebene::Wasser) => tr!("Wasser ändern", "Edit water"),
        _ => tr!("Haus ändern", "Edit house"),
    };
    let mut c = column![halbfett(titel, 15)].spacing(11);
    let flaeche = match d {
        Ding::Flaeche(id) => a.flaeche(id),
        Ding::Zeichnung(_) => None,
    };
    let zeichnung = match d {
        Ding::Zeichnung(id) => a.zeichnung(id),
        Ding::Flaeche(_) => None,
    };
    c = match e {
        Some(Ebene::Grundstuecke) => c
            .push(haeuser_feld(p))
            .push(grundname_feld(p))
            .push(jahre(p)),
        Some(Ebene::Strassen) => {
            c = c.push(strassenname_feld(p));
            if let Some(s) = zeichnung {
                let hier = z.ecke.and_then(|(_, i)| s.breiten.get(i));
                c = match hier {
                    Some(b) => c
                        .push(breite(
                            tr!("Breite an diesem Punkt", "Width at this point"),
                            zahl(*b),
                        ))
                        .push(knopf(
                            tr!("Überall so breit", "This wide everywhere"),
                            Some(Nachricht::UeberallSoBreit),
                        )),
                    None => {
                        let (min, max) = s
                            .breiten
                            .iter()
                            .fold((f64::MAX, 0.0_f64), |(a, b), x| (a.min(*x), b.max(*x)));
                        let wert = if zahl(min) == zahl(max) {
                            zahl(min)
                        } else {
                            trf!("{} bis {}", "{} to {}", zahl(min), zahl(max))
                        };
                        c.push(breite(
                            tr!("Breite der ganzen Straße", "Width of the whole street"),
                            wert,
                        ))
                    }
                };
                c = c.push(jahre(p));
            }
            c
        }
        Some(Ebene::Wasser) => c.push(feld(
            tr!("Name", "Name"),
            tr!("etwa Dorfbach", "e.g. Village Brook"),
            &z.felder.name,
            Nachricht::Name,
        )),
        _ => {
            c = c.push(nummer_feld(p));
            if let Some(b) = flaeche
                .filter(|f| f.nr.is_none())
                .and_then(|f| f.beschriftung.as_ref())
            {
                c = c.push(t(trf!("Im Plan: {b}", "On the plan: {b}")));
            }
            c.push(feld(
                tr!("Name", "Name"),
                tr!("etwa Rathaus", "e.g. Town hall"),
                &z.felder.name,
                Nachricht::Name,
            ))
        }
    };
    if z.felder_geaendert() {
        c = c.push(primaer(tr!("Übernehmen", "Apply"), Nachricht::Speichern));
    }
    let mut knoepfe = column![].spacing(8);
    if z.ecke.is_some() {
        knoepfe = knoepfe.push(knopf(
            if e == Some(Ebene::Strassen) && zeichnung.is_some() {
                tr!("Punkt löschen", "Delete point")
            } else {
                tr!("Ecke löschen", "Delete corner")
            },
            Some(Nachricht::EckeLoeschen),
        ));
    }
    if flaeche.is_some_and(|f| f.pfad_plan.is_some()) {
        knoepfe = knoepfe.push(knopf(
            tr!("Wieder wie im Plan", "Back to the plan"),
            Some(Nachricht::WieImPlan),
        ));
    }
    if super::haus_der_wahl(p).is_some() {
        knoepfe = knoepfe.push(knopf(
            tr!("Haus ansehen", "View house"),
            Some(Nachricht::HausAnsehen),
        ));
    }
    let weg = if e == Some(Ebene::Haeuser) {
        tr!("Von der Karte nehmen", "Remove from the map")
    } else {
        tr!("Löschen", "Delete")
    };
    c.push(knoepfe.push(rot(weg, Nachricht::Loeschen)))
}

/// Rechte Leiste: Angaben zum Gewählten oder Gezeichneten.
pub fn angaben_leiste<'a>(p: &'a ProjektTab, a: &'a PlanAnsicht) -> Element<'a, Message> {
    let z = &p.zeichnen;
    let inhalt = if let Some(nr) = &p.karte_setzen {
        column![
            halbfett(trf!("Haus {nr} setzen", "Place house {nr}"), 15),
            t(tr!("Auf die Karte klicken", "Click on the map")),
            button(t(tr!("Fertig", "Done")))
                .padding([6, 14])
                .style(stil::knopf)
                .on_press(Message::KarteSetzenEnde),
        ]
        .spacing(11)
    } else if z.werkzeug != Werkzeug::Aendern {
        neu(p)
    } else if let Some(d) = z.wahl {
        gewaehlt(p, a, d)
    } else {
        column![t(tr!(
            "Haus, Grundstück oder Straße anklicken",
            "Click a house, plot or street"
        ))]
    };
    leiste(column![
        scrollable(container(inhalt).padding(Padding::ZERO.right(12)))
            .height(Length::Fill)
            .width(Length::Fill),
    ])
}
