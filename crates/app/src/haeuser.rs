//! Workspace Häuser: Übersicht aller Hausnummern und Hausansicht.

use iced::widget::{Space, button, column, container, row, scrollable, stack, text, tooltip};
use iced::{Alignment, Element, Length, Padding};
use kern::HausKurz;

use crate::anordnung::{Bereich, Breite, Teil};
use crate::anzeige;
use crate::app::{FolgeAnsicht, Message, ProjektTab};
use crate::stil;
use crate::ui::{halbfett, klein, t};

/// Gruppen der Übersicht je hundert Nummern: (Titel, von, bis). Die letzte endet beim höchsten Haus.
fn gruppen(haeuser: &[HausKurz]) -> Vec<(String, f64, f64)> {
    let mut hunderter: Vec<u64> = haeuser
        .iter()
        .map(|h| (h.sortierung.max(0.0) / 100.0) as u64)
        .collect();
    hunderter.sort_unstable();
    hunderter.dedup();
    let hoechstes = haeuser.iter().map(|h| h.sortierung).fold(0.0, f64::max) as u64;
    hunderter
        .into_iter()
        .map(|n| {
            let (von, bis) = ((n * 100).max(1), (n * 100 + 99).min(hoechstes.max(1)));
            let titel = if von >= bis {
                von.to_string()
            } else {
                format!("{von}–{bis}")
            };
            (titel, (n * 100) as f64, ((n + 1) * 100) as f64)
        })
        .collect()
}

/// `ki`: Hier arbeitet gerade eine KI.
fn kachel(h: &HausKurz, ki: bool) -> Element<'_, Message> {
    let teil = h.nr.chars().any(|c| !c.is_ascii_digit());
    let nummer = text(h.nr.as_str())
        .size(if teil { 12 } else { 13 })
        .font(stil::SANS_MITTEL);
    let knopf = button(
        container(nummer)
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .width(if h.nr.chars().count() <= 3 {
        Length::Fixed(50.0)
    } else {
        Length::Shrink
    })
    .height(34)
    .padding([0, 8])
    .style(move |th, s| {
        let mut st = stil::knopf(th, s);
        if teil && !matches!(s, button::Status::Hovered) {
            st.background = Some(stil::GRUND_HELL.into());
            st.text_color = stil::TEXT2;
        }
        st.border.color = if matches!(s, button::Status::Hovered) {
            stil::BLAU
        } else {
            stil::LINIE
        };
        if ki {
            st.background = Some(stil::VIOLETT_GRUND.into());
            st.border = stil::rand(stil::VIOLETT, 2.0, st.border.radius.top_left);
        }
        st
    })
    .on_press(Message::HausOeffnen(h.nr.clone()));
    let knopf = container(knopf)
        .width(Length::Shrink)
        .center_x(Length::Shrink);
    let mit_punkt: Element<'_, Message> = if h.pruefen {
        stack![
            container(knopf).padding(Padding {
                top: 0.0,
                right: 0.0,
                bottom: 0.0,
                left: 0.0
            }),
            container(container(Space::new().width(6).height(6)).style(|_| {
                iced::widget::container::Style {
                    background: Some(stil::BERNSTEIN_PUNKT.into()),
                    border: stil::rand(stil::BERNSTEIN_PUNKT, 0.0, 3.0),
                    ..Default::default()
                }
            }))
            .align_right(Length::Fill)
            .padding(Padding {
                top: 4.0,
                right: 4.0,
                bottom: 0.0,
                left: 0.0
            }),
        ]
        .into()
    } else {
        knopf.into()
    };
    let vorschau = container(
        column![
            halbfett(trf!("Haus {}", "House {}", h.nr), 15),
            text(match (&h.erste, &h.letzte) {
                (Some(a), Some(b)) if a != b => format!("{a} … {b}"),
                (Some(a), _) => a.clone(),
                _ => tr!("keine Besitzer genannt", "no owners named").into(),
            })
            .size(13)
            .font(stil::SANS)
            .style(stil::text2),
            klein(trf!(
                "{} Fundstellen{}",
                "{} entries{}",
                h.fundstellen,
                if h.pruefen {
                    tr!(", mit Prüfgrund", ", needs review")
                } else {
                    ""
                }
            )),
        ]
        .spacing(3)
        .width(260),
    )
    .padding([10, 12])
    .style(stil::menue);
    tooltip(mit_punkt, vorschau, tooltip::Position::Bottom)
        .gap(6)
        .into()
}

/// Übersicht aller Häuser als Raster, nach Hunderten gruppiert.
pub fn uebersicht(p: &ProjektTab) -> Element<'_, Message> {
    let teilnummern = p
        .haeuser
        .iter()
        .filter(|h| h.nr.chars().any(|c| !c.is_ascii_digit()))
        .count();
    let zu_pruefen = p.haeuser.iter().filter(|h| h.pruefen).count();
    let wahl = |name: &'static str, n: usize, nur_pruefen: bool| {
        button(
            row![text(name).size(13).font(stil::SANS), klein(n.to_string())]
                .spacing(6)
                .align_y(Alignment::Center),
        )
        .padding([5, 12])
        .style(stil::filter(p.nur_pruefen == nur_pruefen))
        .on_press(Message::FilterPruefen(nur_pruefen))
    };
    let filter = row![
        wahl(tr!("Alle", "All"), p.haeuser.len(), false),
        wahl(tr!("Mit Prüfgrund", "Needs review"), zu_pruefen, true),
        crate::ui::info(tr!(
            "Der Punkt an einer Hausnummer heißt: Mindestens eine Fundstelle ist zu prüfen.",
            "A dot on a house number means: at least one source entry needs review."
        )),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let kopf = row![
        column![
            halbfett(tr!("Alle Häuser", "All houses"), 26),
            row![
                text(trf!("{} Hausnummern", "{} house numbers", p.haeuser.len()))
                    .size(14)
                    .font(stil::SANS)
                    .style(stil::text2),
                crate::ui::info(trf!(
                    "Davon {teilnummern} Teilnummern wie 101 ½. Klick öffnet das Haus, Namen findet die Suche oben rechts.",
                    "{teilnummern} of them part numbers such as 101 ½. A click opens the house, the search at the top right finds names."
                )),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(2)
        .width(Length::Fill),
        filter,
    ]
    .spacing(24)
    .align_y(Alignment::End);

    let mut inhalt = column![kopf].spacing(22);
    if p.haeuser.is_empty() {
        inhalt = inhalt.push(t(tr!("Noch keine Häuser. Bringe unter Quellen › Tabelle importieren eine Quelle ins Projekt oder lege über „Neue Fundstelle“ eine von Hand an.", "No houses yet. Bring a source into the project under Sources › Import table or create an entry by hand with “New source entry”.")));
    }
    for (titel, von, bis) in gruppen(&p.haeuser) {
        let haeuser: Vec<&HausKurz> = p
            .haeuser
            .iter()
            .filter(|h| h.sortierung >= von && h.sortierung < bis && (!p.nur_pruefen || h.pruefen))
            .collect();
        if haeuser.is_empty() {
            continue;
        }
        let mut raster = row![].spacing(6);
        for h in &haeuser {
            raster = raster.push(kachel(
                h,
                p.ki_taetigkeit
                    .as_ref()
                    .is_some_and(|k| k.ist_haus(h.zaehlung_id, &h.nr)),
            ));
        }
        inhalt = inhalt.push(
            column![
                row![
                    halbfett(titel, 14),
                    klein(trf!("{} Häuser", "{} houses", haeuser.len()))
                ]
                .spacing(8)
                .align_y(Alignment::End),
                raster.wrap().vertical_spacing(6),
            ]
            .spacing(8),
        );
    }
    scrollable(
        container(inhalt)
            .padding([24, 32])
            .max_width(1280)
            .center_x(Length::Fill),
    )
    .height(Length::Fill)
    .into()
}

// ---------- Hausansicht ----------

use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke};
use iced::{Point, Rectangle, Renderer, Size, Theme, mouse};
use kern::{
    Beleg, Besitzer, FundstelleDetail, HausAnsicht, NennungDetail, Pruefstand, QuelleImHaus,
};

/// Indizes der Zeilen im Originaltext, die den Namen wie geschrieben enthalten.
///
/// Findet sich der volle Wortlaut auf keiner Zeile (etwa weil der Beruf aus der Folgezeile
/// angehängt wurde), wird es mit kürzeren Anfängen versucht, aber nie mit weniger als
/// zwei Wörtern.
pub fn zeilen_mit(original: &[String], name: Option<&str>) -> Vec<usize> {
    let Some(name) = name.map(str::trim).filter(|n| !n.is_empty()) else {
        return Vec::new();
    };
    let woerter: Vec<&str> = name.split_whitespace().collect();
    let mut laenge = woerter.len();
    loop {
        let suche = woerter[..laenge].join(" ");
        let treffer: Vec<usize> = original
            .iter()
            .enumerate()
            .filter(|(_, z)| z.contains(&suche))
            .map(|(i, _)| i)
            .collect();
        if !treffer.is_empty() || laenge <= 2 {
            return treffer;
        }
        laenge -= 1;
    }
}

/// Achse der Zeitleiste: von–bis in Jahren, auf 20 Jahre gerundet.
fn achse(h: &HausAnsicht) -> (i32, i32) {
    let mut jahre: Vec<i32> = Vec::new();
    for q in &h.quellen {
        jahre.extend(q.quelle.von);
        jahre.extend(q.quelle.bis);
        for f in &q.fundstellen {
            jahre.extend(f.nennungen.iter().filter_map(|n| n.jahr));
        }
    }
    let von = jahre.iter().min().copied().unwrap_or(1800);
    let bis = jahre.iter().max().copied().unwrap_or(1850);
    (
        (von - 5).div_euclid(20) * 20,
        (bis + 24).div_euclid(20) * 20,
    )
}

/// Eine Zeile der Zeitleiste: Balken für den Zeitraum der Quelle, Punkte für Jahre aus der Quelle.
struct Leiste {
    achse: (i32, i32),
    balken: Option<(i32, i32)>,
    punkte: Vec<i32>,
    beschriftung: bool,
}

impl<M> canvas::Program<M> for Leiste {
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
        let (a, b) = self.achse;
        let x = |j: i32| (j - a) as f32 / (b - a).max(1) as f32 * bounds.width;
        let mitte = bounds.height / 2.0;
        if self.beschriftung {
            let mut j = a;
            while j <= b - 10 {
                frame.fill_text(canvas::Text {
                    content: j.to_string(),
                    position: Point::new(x(j).max(0.0), mitte),
                    color: stil::GEDAEMPFT,
                    size: 12.into(),
                    font: stil::SANS,
                    align_y: iced::alignment::Vertical::Center,
                    ..Default::default()
                });
                j += 20;
            }
        }
        if let Some((von, bis)) = self.balken {
            let breite = (x(bis) - x(von)).max(6.0);
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(x(von), mitte - 5.0),
                    Size::new(breite, 10.0),
                    5.0.into(),
                ),
                stil::BALKEN,
            );
        }
        for &j in &self.punkte {
            let kreis = Path::circle(Point::new(x(j), mitte), 6.5);
            frame.fill(&kreis, stil::FLAECHE);
            frame.stroke(
                &kreis,
                Stroke::default().with_color(stil::BLAU).with_width(3.0),
            );
        }
        vec![frame.into_geometry()]
    }
}

fn leiste<'a>(
    achse: (i32, i32),
    balken: Option<(i32, i32)>,
    punkte: Vec<i32>,
    beschriftung: bool,
) -> Element<'a, Message> {
    canvas::Canvas::new(Leiste {
        achse,
        balken,
        punkte,
        beschriftung,
    })
    .width(Length::Fill)
    .height(if beschriftung { 20 } else { 40 })
    .into()
}

fn signatur(q: &QuelleImHaus) -> String {
    q.quelle
        .signatur
        .clone()
        .unwrap_or_else(|| q.quelle.titel.clone())
}

fn zeitraum(q: &QuelleImHaus) -> String {
    match (q.quelle.von, q.quelle.bis) {
        (Some(a), Some(b)) => format!("{a}–{b}"),
        (Some(a), None) => trf!("ab {a}", "from {a}"),
        _ => String::new(),
    }
}

pub(crate) fn person_der_auswahl(h: &HausAnsicht, ereignis: i64) -> Option<&NennungDetail> {
    h.quellen
        .iter()
        .flat_map(|q| &q.fundstellen)
        .flat_map(|f| &f.nennungen)
        .find(|n| n.ereignis_id == ereignis)
}

fn namen<'a>(q: &'a QuelleImHaus, gewaehlt: Option<i64>) -> Element<'a, Message> {
    let mut reihe = row![].spacing(6).align_y(Alignment::Center);
    let mut irgendwer = false;
    let fundstellen = q.fundstellen.iter().filter(|f| f.zaehlt());
    for (fi, f) in fundstellen.enumerate() {
        let genannt: Vec<&NennungDetail> = f
            .nennungen
            .iter()
            .filter(|n| n.rolle != "Eintritt" && n.rolle != "Austritt")
            .collect();
        if genannt.is_empty() {
            continue;
        }
        if fi > 0 && irgendwer {
            reihe = reihe.push(text("|").size(14).style(stil::gedaempft));
        }
        irgendwer = true;
        for (i, n) in genannt.iter().enumerate() {
            if i > 0 {
                reihe = reihe.push(text("›").size(14).style(stil::gedaempft));
            }
            let aktiv = gewaehlt == Some(n.person_id);
            let mut inhalt = row![text(n.name()).size(14).font(stil::SANS)]
                .spacing(6)
                .align_y(Alignment::Center);
            let zusatz = match n.rolle.as_str() {
                "Besitzer" => n.zusatz.clone(),
                rolle => Some(format!(
                    "{}{}",
                    anzeige::rolle(rolle),
                    n.jahr.map(|j| format!(" {j}")).unwrap_or_default()
                )),
            };
            if let Some(z) = zusatz {
                inhalt =
                    inhalt.push(
                        text(z)
                            .size(12)
                            .font(stil::SANS)
                            .style(move |_| text::Style {
                                color: Some(if aktiv {
                                    stil::HELLBLAU
                                } else {
                                    stil::GEDAEMPFT
                                }),
                            }),
                    );
            }
            reihe = reihe.push(
                button(inhalt)
                    .padding([4, 10])
                    .style(stil::chip(aktiv))
                    .on_press(Message::NennungWaehlen(n.ereignis_id)),
            );
        }
    }
    if !irgendwer {
        reihe = reihe.push(klein(tr!("keine Besitzer genannt", "no owners named")));
    }
    for stand in [
        Pruefstand::Unsicher,
        Pruefstand::KiUnsicher,
        Pruefstand::KiUngeprueft,
    ] {
        // was im Lesepult offen ist, hat unten sein eigenes Kennzeichen
        let da = |f: &FundstelleDetail| {
            f.pruefstand == stand && (f.lesepult.is_none() || stand.ki_offen())
        };
        if q.fundstellen.iter().any(da) {
            reihe = reihe.push(crate::ki::marke(stand, false));
        }
    }
    if q.fundstellen
        .iter()
        .any(|f| f.zaehlt() && f.lesepult_offen())
    {
        reihe = reihe.push(crate::lesepult::marke(true));
    }
    reihe.wrap().vertical_spacing(6).into()
}

/// Jahre eines Besitzers für die linke Spalte; `true`, wenn nur der Zeitraum der Quellen bekannt ist.
fn jahre(b: &Besitzer) -> (String, bool) {
    let spanne = |(x, y): (i32, i32)| {
        if x == y {
            x.to_string()
        } else {
            format!("{x}–{y}")
        }
    };
    match (b.ab, b.bis, b.genannt, b.zeitraum_quellen) {
        (Some(x), Some(y), _, _) => (spanne((x, y)), false),
        (Some(x), None, _, _) => (trf!("ab {x}", "from {x}"), false),
        (None, Some(y), _, _) => (trf!("bis {y}", "until {y}"), false),
        (None, None, Some(g), _) => (trf!("genannt {}", "named {}", spanne(g)), false),
        (None, None, None, Some(z)) => (trf!("in Quellen {}", "in sources {}", spanne(z)), true),
        _ => (String::new(), true),
    }
}

/// Beschriftung eines Beleg-Knopfs, etwa „B VII 5 · Eintritt 1828“ oder „B VII 1 als Nr. 179 ½“.
fn beleg_text(b: &Beleg) -> String {
    let mut s = b.quelle.clone();
    if let Some(als) = &b.als {
        // „Nr. 179 ½ (Zählung 1796)“ → „als Nr. 179 ½“
        s.push_str(&trf!(
            " als {}",
            " as {}",
            als.split(" (").next().unwrap_or(als)
        ));
    }
    let jahr = b.jahr.map(|j| j.to_string());
    let zusatz = match (b.rolle.as_str(), jahr) {
        ("Besitzer", j) => j,
        (rolle, Some(j)) => Some(format!("{} {j}", anzeige::rolle(rolle))),
        (rolle, None) => Some(anzeige::rolle(rolle).to_string()),
    };
    if let Some(z) = zusatz {
        s.push_str(&format!(" · {z}"));
    }
    if b.lesepult_offen {
        s.push_str(tr!(" · offen im Lesepult", " · open in Lesepult"));
    }
    if !b.pruefstand.text().is_empty() && !(b.lesepult_offen && !b.pruefstand.ki_offen()) {
        s.push_str(&format!(" · {}", b.pruefstand.text()));
    }
    s
}

/// Vorschau eines Belegs: Stelle in der Quelle, Zählung und Schreibung des Namens.
fn beleg_vorschau<'a>(b: &Beleg) -> Element<'a, Message> {
    let mut c = column![halbfett(format!("{}, {}", b.quelle, b.angabe), 13)].spacing(2);
    if let Some(als) = &b.als {
        c = c.push(klein(trf!("als {als}", "as {als}")));
    }
    if let Some(n) = &b.name_original {
        c = c.push(klein(trf!("geschrieben: {n}", "written: {n}")));
    }
    container(c).padding([8, 10]).style(stil::menue).into()
}

/// Jahre einer Stufe gemeinsamer Besitzer: die Jahre aller zusammen.
fn stufe_jahre(stufe: &[Besitzer]) -> (String, bool) {
    if let [b] = stufe {
        return jahre(b);
    }
    let gesamt = Besitzer {
        ab: stufe.iter().filter_map(|b| b.ab).min(),
        bis: stufe.iter().filter_map(|b| b.bis).max(),
        genannt: stufe
            .iter()
            .filter_map(|b| b.genannt)
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))),
        zeitraum_quellen: stufe
            .iter()
            .filter_map(|b| b.zeitraum_quellen)
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))),
        ..stufe[0].clone()
    };
    jahre(&gesamt)
}

/// Mit `schmal` stehen die Belege unter den Namen statt daneben.
///
/// Fortlaufende Besitzerfolge: eine Zeile je Stufe (gemeinsame Besitzer zusammen, „und“)
/// mit Jahren, Namen und Belegen. Eine ausdrücklich genannte Nachfolge („nun“) ohne eigenes
/// Jahr steht als „Nachfolger, ohne Jahr“ da.
fn folge<'a>(
    folge: &[Besitzer],
    auswahl: Option<i64>,
    person: Option<i64>,
    schmal: bool,
) -> Element<'a, Message> {
    if folge.is_empty() {
        return klein(tr!("keine Besitzer genannt", "no owners named")).into();
    }
    let mut liste = column![];
    for (i, stufe) in kern::folge::stufen(folge).into_iter().enumerate() {
        let erster = &stufe[0];
        let (mut jahre, mut gedaempft) = stufe_jahre(stufe);
        let ohne_jahr = stufe
            .iter()
            .all(|b| b.ab.is_none() && b.bis.is_none() && b.genannt.is_none());
        if erster.nachfolger && ohne_jahr {
            jahre = tr!("Nachfolger, ohne Jahr", "Successor, no year").into();
            gedaempft = true;
        }
        // sichere Jahre aus der Quelle halbfett, der bloße Quellenzeitraum gedämpft
        let jahre = if gedaempft {
            klein(jahre)
        } else {
            text(jahre)
                .size(13)
                .font(stil::SANS_MITTEL)
                .style(stil::text2)
        };
        let mut namen = row![].spacing(6).align_y(Alignment::Center);
        if erster.nachfolger {
            namen = namen.push(
                text(tr!("nun", "now"))
                    .size(13)
                    .font(stil::SANS)
                    .style(stil::gedaempft),
            );
        }
        for (j, b) in stufe.iter().enumerate() {
            if j > 0 {
                namen = namen.push(
                    text(tr!("und", "and"))
                        .size(13)
                        .font(stil::SANS)
                        .style(stil::gedaempft),
                );
            }
            let aktiv = person.is_some_and(|id| b.person_ids.contains(&id));
            let mut name = row![text(b.name.clone()).size(14).font(stil::SANS)]
                .spacing(6)
                .align_y(Alignment::Center);
            if !b.berufe.is_empty() {
                name = name.push(text(b.berufe.join(", ")).size(12).font(stil::SANS).style(
                    move |_| text::Style {
                        color: Some(if aktiv {
                            stil::HELLBLAU
                        } else {
                            stil::GEDAEMPFT
                        }),
                    },
                ));
            }
            namen = namen.push(
                button(name)
                    .padding([4, 10])
                    .style(stil::chip(aktiv))
                    .on_press_maybe(
                        b.belege
                            .first()
                            .map(|x| Message::NennungWaehlen(x.ereignis_id)),
                    ),
            );
        }
        if stufe.iter().any(|b| !b.gesichert) {
            namen = namen.push(
                klein(tr!("unsicher, erst prüfen", "uncertain, review first"))
                    .style(stil::bernstein),
            );
        }
        let mut belege = row![].spacing(4);
        for beleg in stufe.iter().flat_map(|b| &b.belege) {
            let knopf = button(text(beleg_text(beleg)).size(12).font(stil::SANS))
                .padding([2, 8])
                .style(stil::filter(auswahl == Some(beleg.ereignis_id)))
                .on_press(Message::NennungWaehlen(beleg.ereignis_id));
            belege = belege
                .push(tooltip(knopf, beleg_vorschau(beleg), tooltip::Position::Bottom).gap(4));
        }
        if i > 0 {
            liste = liste.push(crate::ui::linie());
        }
        let (namen, belege) = (
            namen.wrap().vertical_spacing(4),
            belege.wrap().vertical_spacing(4),
        );
        let zeile = if schmal {
            row![
                container(jahre).width(110),
                column![namen, belege].spacing(5).width(Length::Fill),
            ]
        } else {
            row![
                container(jahre).width(150),
                container(namen).width(Length::FillPortion(2)),
                container(belege).width(Length::FillPortion(3)),
            ]
        };
        liste = liste.push(zeile.spacing(18).align_y(Alignment::Center).padding([8, 0]));
    }
    liste.into()
}

/// Was aus dem Lesepult nicht mitzählt, etwa Kirchenbücher, steht in einem eigenen Abschnitt.
fn zaehlende_quellen(h: &HausAnsicht) -> Vec<&QuelleImHaus> {
    h.quellen
        .iter()
        .filter(|q| q.fundstellen.iter().any(|f| f.zaehlt()))
        .collect()
}

/// Der Satz unter der Hausnummer: Lage, Jahre und Zahl der Quellen.
fn zusammenfassung(h: &HausAnsicht) -> String {
    let quellen = zaehlende_quellen(h);
    let mut jahre: Vec<i32> = quellen
        .iter()
        .flat_map(|q| [q.quelle.von, q.quelle.bis])
        .flatten()
        .collect();
    jahre.extend(
        quellen
            .iter()
            .flat_map(|q| &q.fundstellen)
            .filter(|f| f.zaehlt())
            .flat_map(|f| &f.nennungen)
            .filter_map(|n| n.jahr),
    );
    let lage = h
        .lage
        .as_ref()
        .map(|l| format!("{}. ", erster_gross(l)))
        .unwrap_or_default();
    if quellen.is_empty() && !crate::lesepult::nur_kirchenbuecher(h) {
        trf!(
            "{lage}Bisher nur im Lesepult genannt.",
            "{lage}So far only named in Lesepult."
        )
    } else if quellen.is_empty() && !h.quellen.is_empty() {
        trf!(
            "{lage}Bisher nur aus Kirchenbüchern bekannt.",
            "{lage}So far only known from church registers."
        )
    } else {
        trf!(
            "{lage}Genannt {} in {} {}.",
            "{lage}Named {} in {} {}.",
            match (jahre.iter().min(), jahre.iter().max()) {
                (Some(x), Some(y)) => trf!("von {x} bis {y}", "from {x} to {y}"),
                _ => tr!("ohne Jahr", "no year").into(),
            },
            quellen.len(),
            if quellen.len() == 1 {
                tr!("Quelle", "Source")
            } else {
                tr!("Quellen", "sources")
            }
        )
    }
}

/// Das Haus neben der Karte: dasselbe wie in [`haus`], in einer Spalte untereinander. Ein Klick
/// auf einen Namen zeigt an derselben Stelle, woher er stammt.
pub fn neben_der_karte<'a>(p: &'a ProjektTab, h: &'a HausAnsicht) -> Element<'a, Message> {
    let nennung = p.auswahl.and_then(|e| person_der_auswahl(h, e));
    if let Some(n) = nennung {
        return herkunft(p, h, n);
    }
    let nachbar = |ziel: &'a Option<String>, pfad, davor: bool| {
        ziel.as_ref().map(|nr| {
            let zeichen = crate::ui::symbol(pfad, 14.0, stil::TINTE);
            let inhalt = if davor {
                row![zeichen, t(nr.as_str())]
            } else {
                row![t(nr.as_str()), zeichen]
            };
            button(inhalt.spacing(5).align_y(Alignment::Center))
                .padding([5, 10])
                .style(stil::knopf)
                .on_press(Message::KarteHaus(nr.clone()))
        })
    };
    let kopf = row![
        // im schmalen Fenster rutschen die Knöpfe unter die Nummer
        container(
            row![
                halbfett(trf!("Haus {}", "House {}", h.nr), 24),
                row![
                    nachbar(&h.vorher, crate::ui::pfad::ZURUECK, true),
                    nachbar(&h.nachher, crate::ui::pfad::WEITER, false),
                    button(t(tr!("Groß öffnen", "Open in full")))
                        .padding([5, 10])
                        .style(stil::knopf)
                        .on_press(Message::KarteHausGross),
                ]
                .spacing(6),
            ]
            .spacing(18)
            .align_y(Alignment::Center)
            .wrap()
            .vertical_spacing(6)
        )
        .width(Length::Fill),
        button(crate::ui::symbol(crate::ui::pfad::KREUZ, 16.0, stil::TEXT2))
            .padding(6)
            .style(stil::flach)
            .on_press(Message::KarteHausZu),
    ]
    .spacing(8)
    .align_y(Alignment::Start);
    let mut oben = column![
        kopf,
        text(zusammenfassung(h))
            .size(14)
            .font(stil::SANS)
            .style(stil::text2)
    ]
    .spacing(4);
    oben = oben.push(crate::zaehlungen::im_haus(p, h));
    for (angaben, andere) in p.grundstuecke(h) {
        let mut zeile = row![klein(angaben)].spacing(6).align_y(Alignment::Center);
        for nr in andere {
            zeile = zeile.push(
                button(text(nr).size(12).font(stil::SANS))
                    .padding([2, 8])
                    .style(stil::filter(false))
                    .on_press(Message::KarteHaus(nr.to_string())),
            );
        }
        oben = oben.push(zeile.wrap().vertical_spacing(4));
    }
    let inhalt = column![
        oben,
        crate::ui::linie(),
        halbfett(tr!("Besitzerfolge", "Succession of owners"), 17),
        folge(&h.besitzerfolge(), None, None, true),
    ]
    .extend(wertgeschichte(h))
    .extend(crate::lesepult::genannt(h, None))
    .spacing(14)
    .padding([18, 20]);
    container(scrollable(inhalt).width(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(stil::weiss)
        .into()
}

/// Ansicht eines Hauses: Besitzerfolge fortlaufend oder nach Quellen, rechts die Herkunft
/// der gewählten Nennung.
pub fn haus<'a>(p: &'a ProjektTab, h: &'a HausAnsicht) -> Vec<Teil<'a>> {
    let nav_knopf = |beschriftung: Element<'a, Message>, ziel: Option<&String>| {
        button(beschriftung)
            .padding([6, 12])
            .style(stil::knopf)
            .on_press_maybe(ziel.map(|z| Message::HausOeffnen(z.clone())))
    };
    let navigation = row![
        button(
            row![
                crate::ui::symbol(crate::ui::pfad::RASTER, 14.0, stil::TINTE),
                t(tr!("Alle Häuser", "All houses"))
            ]
            .spacing(7)
            .align_y(Alignment::Center)
        )
        .padding([6, 12])
        .style(stil::knopf)
        .on_press(Message::AlleHaeuser),
        auf_der_karte(p, h),
        Space::new().width(Length::Fill),
        nav_knopf(
            row![
                crate::ui::symbol(crate::ui::pfad::ZURUECK, 14.0, stil::TINTE),
                t(h.vorher.clone().unwrap_or_default())
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
            h.vorher.as_ref()
        ),
        nav_knopf(
            row![
                t(h.nachher.clone().unwrap_or_default()),
                crate::ui::symbol(crate::ui::pfad::WEITER, 14.0, stil::TINTE)
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
            h.nachher.as_ref()
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let (a, b) = achse(h);
    let quellen = zaehlende_quellen(h);
    let gewaehlt = p
        .auswahl
        .and_then(|e| person_der_auswahl(h, e))
        .map(|n| n.person_id);

    let mut tabelle = column![
        row![
            Space::new().width(110),
            container(leiste((a, b), None, Vec::new(), true)).width(Length::FillPortion(5)),
            Space::new().width(Length::FillPortion(6)),
        ]
        .spacing(18)
    ];
    for q in quellen {
        let punkte: Vec<i32> = q
            .fundstellen
            .iter()
            .filter(|f| f.zaehlt())
            .flat_map(|f| &f.nennungen)
            .filter_map(|n| n.jahr)
            .collect();
        let balken = q.quelle.von.zip(q.quelle.bis.or(q.quelle.von));
        tabelle = tabelle.push(crate::ui::linie()).push(
            row![
                {
                    let mut c = column![halbfett(signatur(q), 14), klein(zeitraum(q))];
                    if let Some(als) = &q.als {
                        // „Nr. 179 ½ (Zählung 1796)“ → „als Nr. 179 ½“
                        let nr = als.split(" (").next().unwrap_or(als);
                        c = c.push(klein(trf!("als {nr}", "as {nr}")));
                    }
                    c.width(110)
                },
                container(leiste((a, b), balken, punkte, false)).width(Length::FillPortion(5)),
                container(namen(q, gewaehlt))
                    .width(Length::FillPortion(6))
                    .padding([6, 0]),
            ]
            .spacing(18)
            .align_y(Alignment::Center)
            .padding([6, 0]),
        );
    }
    let umschalter = {
        let knopf = |name: &'static str, ansicht: FolgeAnsicht| {
            button(text(name).size(13).font(stil::SANS))
                .padding([4, 10])
                .style(stil::filter(p.folge_ansicht == ansicht))
                .on_press(Message::FolgeAnsichtWaehlen(ansicht))
        };
        row![
            knopf(tr!("Fortlaufend", "Continuous"), FolgeAnsicht::Fortlaufend),
            knopf(tr!("Nach Quellen", "By source"), FolgeAnsicht::NachQuellen),
        ]
        .spacing(6)
    };
    let (inhalt, hinweis): (Element<'a, Message>, &str) = match p.folge_ansicht {
        FolgeAnsicht::Fortlaufend => (
            folge(&h.besitzerfolge(), p.auswahl, gewaehlt, false),
            tr!(
                "Reihenfolge aus der Folge in den Quellen; „und“: gemeinsame Besitzer, „nun“: Nachfolger. Jahre nur, wo sie in der Quelle stehen.",
                "Order taken from the sequence in the sources; “and”: joint owners, “now”: successor. Years only where the source has them."
            ),
        ),
        FolgeAnsicht::NachQuellen => (
            tabelle.into(),
            tr!(
                "Balken: Zeitraum der Quelle. Punkte: Jahr, wie es in der Quelle steht. Besitzjahre werden nicht geschätzt.",
                "Bars: period of the source. Dots: year as given in the source. Years of ownership are not estimated."
            ),
        ),
    };
    let karte = container(
        column![
            row![
                halbfett(tr!("Besitzerfolge", "Succession of owners"), 17),
                klein(tr!(
                    "Klick auf einen Namen zeigt, woher er stammt",
                    "A click on a name shows where it comes from"
                ))
                .width(Length::Fill),
                umschalter,
            ]
            .spacing(14)
            .align_y(Alignment::Center),
            inhalt,
            klein(hinweis),
        ]
        .extend(wertgeschichte(h))
        .spacing(10),
    )
    .padding([18, 20])
    .style(stil::karte);

    let haupt = scrollable(
        column![
            navigation,
            {
                let mut c = column![
                    halbfett(trf!("Haus {}", "House {}", h.nr), 30),
                    text(zusammenfassung(h))
                        .size(14)
                        .font(stil::SANS)
                        .style(stil::text2)
                ]
                .spacing(4);
                if let Some(z) = crate::zaehlungen::im_haus(p, h) {
                    c = c.push(z);
                }
                c
            },
            karte
        ]
        .extend(crate::lesepult::genannt(h, gewaehlt))
        .spacing(20)
        .padding([20, 40]),
    )
    .width(Length::Fill)
    .height(Length::Fill);

    let mut teile = vec![Teil::mitte(tr!("Haus", "House"), haupt)];
    if let Some(n) = p.auswahl.and_then(|e| person_der_auswahl(h, e)) {
        teile.push(Teil::neu(
            Bereich::Daneben,
            "herkunft",
            tr!("Herkunft", "Provenance"),
            Breite::Anteil(0.4, 320.0, 460.0),
            herkunft(p, h, n),
        ));
    }
    teile
}

/// Breite der ersten Spalte (Gebäude) und einer Quellenspalte der Wertgeschichte.
const WERT_GEBAEUDE_BREITE: f32 = 170.0;
const WERT_SPALTE_BREITE: f32 = 112.0;

/// Ganze Gulden mit Tausenderpunkt: 1050 → „1.050“.
fn gulden(n: i64) -> String {
    let aus = anzeige::tausender(n.unsigned_abs());
    if n < 0 { format!("-{aus}") } else { aus }
}

/// Ein Wert, wie er in der Quelle steht: lesbar als Zahl, mit Bruch oder Komma im Wortlaut,
/// unlesbar als Wortlaut (zweiter Teil `true`).
fn wert_anzeige(s: &kern::gebaeude::Schaetzung) -> (String, bool) {
    match (s.wert, s.text.as_deref()) {
        (Some(_), Some(t)) if t.chars().any(|c| "/,½¼¾⅓⅔⅛".contains(c)) => {
            (t.to_string(), false)
        }
        (Some(w), _) => (gulden(w), false),
        (None, Some(t)) => (t.to_string(), true),
        (None, None) => (tr!("ohne Wert", "no value").into(), true),
    }
}

/// Wertgeschichte unter der Besitzerfolge: je Gebäude die Versicherungswerte über die
/// Quellen, darunter die Summe je Quelle. Nur Werte, die in den Quellen stehen.
fn wertgeschichte<'a>(h: &HausAnsicht) -> Option<Element<'a, Message>> {
    let w = kern::wertgeschichte(h);
    if w.ist_leer() {
        return None;
    }
    let zelle = |inhalt: Element<'a, Message>| container(inhalt).width(WERT_SPALTE_BREITE);
    let mut kopf = row![Space::new().width(WERT_GEBAEUDE_BREITE)].spacing(0);
    for q in &w.quellen {
        let mut c = column![halbfett(q.name.clone(), 13)].spacing(1);
        // Jahr der Schätzung, ohne Datum der Zeitraum der Quelle
        let mut unter = match (q.jahr, q.von, q.bis) {
            (Some(j), ..) => j.to_string(),
            (None, Some(a), Some(b)) if a != b => format!("{a}–{b}"),
            (None, Some(a), _) => a.to_string(),
            _ => String::new(),
        };
        if q.abschrift {
            unter = trf!("{unter} Abschrift", "{unter} copy").trim().to_string();
        }
        if !unter.is_empty() {
            c = c.push(klein(unter));
        }
        kopf = kopf.push(zelle(c.into()));
    }
    let mut tabelle = column![kopf].spacing(0);
    for z in &w.zeilen {
        let spalten_jahre = w.quellen.iter().map(|q| q.jahr);
        let mut r = row![
            container(text(z.gebaeude.clone()).size(13).font(stil::SANS))
                .width(WERT_GEBAEUDE_BREITE)
        ]
        .align_y(Alignment::Center);
        for (werte, spalten_jahr) in z.werte.iter().zip(spalten_jahre) {
            let inhalt: Element<'a, Message> = if werte.is_empty() {
                text("·")
                    .size(13)
                    .font(stil::SANS)
                    .style(stil::gedaempft)
                    .into()
            } else {
                let teile: Vec<(String, bool)> = werte.iter().map(wert_anzeige).collect();
                let unklar = teile.iter().any(|t| t.1);
                let beschriftung = teile
                    .into_iter()
                    .map(|t| t.0)
                    .collect::<Vec<_>>()
                    .join(" → ");
                let mut c = column![
                    text(beschriftung)
                        .size(13)
                        .font(stil::SANS)
                        .style(if unklar { stil::bernstein } else { stil::text2 })
                ];
                let mut jahre: Vec<String> = werte
                    .iter()
                    .filter_map(|s| s.jahr)
                    .filter(|j| Some(*j) != spalten_jahr)
                    .map(|j| j.to_string())
                    .collect();
                jahre.dedup();
                if !jahre.is_empty() {
                    c = c.push(klein(jahre.join(" → ")));
                }
                for stand in [
                    Pruefstand::KiUngeprueft,
                    Pruefstand::KiUnsicher,
                    Pruefstand::Unsicher,
                ] {
                    let da = |s: &kern::gebaeude::Schaetzung| {
                        s.pruefstand == stand && (!s.lesepult_offen || stand.ki_offen())
                    };
                    if werte.iter().any(da) {
                        let hinweis = klein(stand.text());
                        c = c.push(if stand.zaehlt() {
                            hinweis
                        } else {
                            hinweis.style(stil::bernstein)
                        });
                    }
                }
                if werte.iter().any(|s| s.lesepult_offen) {
                    c = c.push(
                        klein(tr!("offen im Lesepult", "open in Lesepult")).style(stil::bernstein),
                    );
                }
                c.into()
            };
            r = r.push(zelle(inhalt));
        }
        tabelle = tabelle
            .push(crate::ui::linie())
            .push(container(r).padding([5, 0]));
    }
    let mut summe =
        row![container(halbfett(tr!("Summe", "Total"), 13)).width(WERT_GEBAEUDE_BREITE)];
    let mut unvollstaendig = false;
    let mut unsicher = false;
    for q in &w.quellen {
        let mut t = q
            .summe
            .iter()
            .map(|s| gulden(*s))
            .collect::<Vec<_>>()
            .join(" → ");
        if q.unsicher && q.summe.iter().all(|s| *s == 0) {
            t = "–".into();
        }
        if !q.vollstaendig {
            t.push_str(" *");
            unvollstaendig |= !q.unsicher;
            unsicher |= q.unsicher;
        }
        summe = summe.push(zelle(halbfett(t, 13).into()));
    }
    tabelle = tabelle
        .push(crate::ui::linie())
        .push(container(summe).padding([5, 0]));
    let mut hinweis = String::from(tr!(
        "Versicherungswerte in Gulden, wie sie in den Quellen stehen; „→“: Neuschätzung. Unter der Quelle das Jahr der Schätzung, ohne Datum ihr Zeitraum. Die Summe zählt nur genannte Werte.",
        "Insured values in gulden as they appear in the sources; “→”: new valuation. Below the source the year of the valuation; without a date, its period. The total only counts values that are named."
    ));
    if unvollstaendig {
        hinweis.push_str(tr!(
            " * Ein Gebäude hat keinen lesbaren Wert.",
            " * One building has no readable value."
        ));
    }
    if unsicher {
        hinweis.push_str(tr!(
            " * Unsichere Werte zählen erst nach dem Prüfen mit.",
            " * Uncertain values only count once reviewed."
        ));
    }
    Some(
        column![
            crate::ui::linie(),
            halbfett(tr!("Wertgeschichte", "Valuation history"), 17),
            scrollable(tabelle).direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::new().width(4).scroller_width(4)
            )),
            klein(hinweis),
        ]
        .spacing(10)
        .into(),
    )
}

/// Knopf „Auf der Karte zeigen“, wenn das Haus eine Fläche in einem Plan hat.
fn auf_der_karte<'a>(p: &'a ProjektTab, h: &'a HausAnsicht) -> Element<'a, Message> {
    let flaeche = p
        .projekt
        .flaechen_des_hauses(h.haus_id)
        .ok()
        .and_then(|l| l.first().map(|x| x.1));
    match flaeche {
        Some(f) => button(
            row![
                crate::ui::symbol(crate::ui::pfad::KARTE, 14.0, stil::TINTE),
                t(tr!("Auf der Karte zeigen", "Show on the map"))
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        )
        .padding([6, 12])
        .style(stil::knopf)
        .on_press(Message::KarteZeigen(f))
        .into(),
        None => Space::new().into(),
    }
}

/// Jahre der Nennungen in einem Haus; `true`, wenn nur der Zeitraum der Quellen bekannt ist.
fn jahre_im_haus(h: &kern::NennungenImHaus) -> Option<(String, bool)> {
    let spanne = |x: i32, y: i32| {
        if x == y {
            x.to_string()
        } else {
            format!("{x}–{y}")
        }
    };
    let jahre: Vec<i32> = h.nennungen.iter().filter_map(|n| n.jahr).collect();
    if let (Some(x), Some(y)) = (jahre.iter().min(), jahre.iter().max()) {
        return Some((spanne(*x, *y), false));
    }
    let von = h
        .nennungen
        .iter()
        .filter_map(|n| n.quelle_zeitraum)
        .map(|z| z.0)
        .min()?;
    let bis = h
        .nennungen
        .iter()
        .filter_map(|n| n.quelle_zeitraum)
        .map(|z| z.1)
        .max()?;
    Some((trf!("Quellen {}", "Sources {}", spanne(von, bis)), true))
}

/// Angehörige einer Person mit Bezeichnung, nur was bekannt ist.
pub(crate) fn angehoerige(a: &kern::PersonAnsicht) -> Vec<(&'static str, Vec<&str>)> {
    let mut aus = Vec::new();
    for (titel, einer) in [
        (tr!("Vater", "Father"), &a.vater),
        (tr!("Mutter", "Mother"), &a.mutter),
    ] {
        if let Some(x) = einer {
            aus.push((titel, vec![x.name.as_str()]));
        }
    }
    for (eins, viele, liste) in [
        (
            tr!("Ehe mit", "Marriage to"),
            tr!("Ehen mit", "Marriages to"),
            &a.ehepartner,
        ),
        (tr!("Kind", "Child"), tr!("Kinder", "Children"), &a.kinder),
    ] {
        if !liste.is_empty() {
            let titel = if liste.len() == 1 { eins } else { viele };
            aus.push((titel, liste.iter().map(|x| x.name.as_str()).collect()));
        }
    }
    aus
}

/// Herkunft-Leiste: die anderen Häuser der Person, die Familie, ähnliche Personen.
fn person_abschnitt<'a>(
    a: &'a kern::PersonAnsicht,
    h: &'a HausAnsicht,
    aehnliche: usize,
) -> Option<Element<'a, Message>> {
    let mut c = column![].spacing(8);
    let mut leer = true;
    let andere: Vec<&kern::NennungenImHaus> = a
        .haeuser
        .iter()
        .filter(|x| x.haus.as_ref().is_none_or(|k| k.haus_id != h.haus_id))
        .collect();
    if !andere.is_empty() {
        leer = false;
        let mut haeuser = column![halbfett(tr!("Auch genannt in", "Also named in"), 14)].spacing(4);
        for x in andere {
            let n = x.nennungen.len();
            let mut zusatz = vec![trf!(
                "{n} Nennung{}",
                "{n} mention{}",
                if n == 1 { "" } else { tr!("en", "s") }
            )];
            let jahre = jahre_im_haus(x);
            let Some(k) = &x.haus else {
                haeuser = haeuser.push(klein(trf!(
                    "ohne Haus · {}",
                    "no house · {}",
                    zusatz.join(" · ")
                )));
                continue;
            };
            zusatz.insert(0, k.zaehlung.clone());
            let mut inhalt = row![
                text(trf!("Nr. {}", "No. {}", k.nr))
                    .size(14)
                    .font(stil::SANS_MITTEL),
                klein(zusatz.join(" · ")),
            ]
            .spacing(8)
            .align_y(Alignment::Center);
            if let Some((j, gedaempft)) = jahre {
                inhalt = inhalt.push(Space::new().width(Length::Fill));
                inhalt = inhalt.push(if gedaempft {
                    klein(j)
                } else {
                    text(j).size(13).font(stil::SANS_MITTEL).style(stil::text2)
                });
            }
            haeuser = haeuser.push(
                button(inhalt)
                    .padding([5, 10])
                    .width(Length::Fill)
                    .style(stil::karten_knopf(false))
                    .on_press(Message::HausInZaehlung(k.zaehlung_id, k.nr.clone())),
            );
        }
        c = c.push(haeuser);
    }
    let verwandt = |titel: &'a str, namen: Vec<&'a str>| {
        row![
            klein(titel).width(56),
            text(namen.join(", "))
                .size(13)
                .font(stil::SANS)
                .width(Length::Fill)
        ]
        .spacing(8)
    };
    for (titel, namen) in angehoerige(a) {
        leer = false;
        c = c.push(verwandt(titel, namen));
    }
    if aehnliche > 0 {
        leer = false;
        c = c.push(
            button(
                row![
                    crate::ui::symbol(crate::ui::pfad::PERSON, 14.0, stil::TINTE),
                    text(trf!(
                        "Ähnliche Personen in anderen Häusern ({aehnliche})",
                        "Similar persons in other houses ({aehnliche})"
                    ))
                    .size(13)
                    .font(stil::SANS)
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([5, 10])
            .style(stil::knopf)
            .on_press(Message::PersonenFokus(Some(a.id))),
        );
    }
    (!leer).then(|| c.into())
}

fn erster_gross(s: &str) -> String {
    let mut z = s.chars();
    z.next()
        .map(|c| c.to_uppercase().chain(z).collect())
        .unwrap_or_default()
}

pub(crate) fn originaltext<'a>(f: &'a FundstelleDetail, hell: &[usize]) -> Element<'a, Message> {
    let mut zeilen = column![];
    for (i, z) in f.original.iter().enumerate() {
        // in der schmalen Leiste umbrechen, damit alles ohne seitliches Scrollen lesbar ist
        let inhalt = crate::ui::mono(z.replace('\t', "   ")).wrapping(text::Wrapping::WordOrGlyph);
        let zeile = container(inhalt).padding([3, 10]);
        zeilen = zeilen.push(if hell.contains(&i) {
            zeile.style(stil::markiert)
        } else {
            zeile
        });
    }
    container(zeilen.width(Length::Fill))
        .style(|_| iced::widget::container::Style {
            background: Some(iced::Color::from_rgb8(0xFB, 0xFB, 0xF8).into()),
            border: stil::rand(stil::SCHWEBE, 1.0, 6.0),
            ..Default::default()
        })
        .width(Length::Fill)
        .into()
}

/// Seitenleiste „Herkunft“: alle Fundstellen dieses Hauses, die die gewählte Person nennen.
fn herkunft<'a>(
    p: &'a ProjektTab,
    h: &'a HausAnsicht,
    gewaehlt: &'a NennungDetail,
) -> Element<'a, Message> {
    let fundstellen: Vec<&FundstelleDetail> = h
        .quellen
        .iter()
        .flat_map(|q| &q.fundstellen)
        .filter(|f| {
            f.nennungen
                .iter()
                .any(|n| n.person_id == gewaehlt.person_id)
        })
        .collect();
    let berufe: Vec<String> = fundstellen
        .iter()
        .flat_map(|f| &f.nennungen)
        .filter(|n| n.person_id == gewaehlt.person_id)
        .filter_map(|n| n.beruf.clone())
        .fold(Vec::new(), |mut v, b| {
            if !v.contains(&b) {
                v.push(b);
            }
            v
        });
    let unterzeile = trf!(
        "{}In {} {} genannt.",
        "{}Named in {} {}.",
        if berufe.is_empty() {
            String::new()
        } else {
            format!("{}. ", berufe.join(", "))
        },
        fundstellen.len(),
        if fundstellen.len() == 1 {
            tr!("Fundstelle", "source entry")
        } else {
            tr!("Fundstellen", "source entries")
        }
    );
    let kopf = row![
        column![
            klein(tr!("Herkunft", "Provenance")),
            halbfett(gewaehlt.name(), 19),
            text(unterzeile)
                .size(13)
                .font(stil::SANS)
                .style(stil::text2)
        ]
        .spacing(2)
        .width(Length::Fill),
        button(crate::ui::symbol(crate::ui::pfad::KREUZ, 16.0, stil::TEXT2))
            .padding(6)
            .style(stil::flach)
            .on_press(Message::HerkunftSchliessen),
    ]
    .align_y(Alignment::Start);

    let mut liste = column![kopf].spacing(16);
    let person = p
        .herkunft_person
        .as_ref()
        .filter(|a| a.id == gewaehlt.person_id);
    if let Some(abschnitt) = person.and_then(|a| person_abschnitt(a, h, p.herkunft_aehnliche)) {
        liste = liste.push(abschnitt);
    }
    for f in fundstellen {
        let name_original = f
            .nennungen
            .iter()
            .find(|n| n.person_id == gewaehlt.person_id)
            .and_then(|n| n.name_original.as_deref());
        let hell = zeilen_mit(&f.original, name_original);
        let mut kopf_f =
            row![halbfett(format!("{}, {}", f.quelle_titel, f.angabe), 14).width(Length::Fill)]
                .spacing(8)
                .align_y(Alignment::Center);
        let bearbeiten = button(
            row![
                crate::ui::symbol(crate::ui::pfad::STIFT, 13.0, stil::TINTE),
                text(tr!("Fundstelle bearbeiten", "Edit source entry"))
                    .size(13)
                    .font(stil::SANS)
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([5, 10])
        .style(stil::knopf)
        .on_press(Message::FundstelleBearbeiten(f.id));
        if f.lesepult.is_some() {
            kopf_f = kopf_f.push(crate::lesepult::marke(f.lesepult_offen()));
        }
        let ki_aus_lesepult = f.lesepult.as_ref().is_some_and(|l| l.ki.is_some());
        if f.lesepult.is_none() || ki_aus_lesepult {
            kopf_f = kopf_f.push(crate::ki::marke(f.pruefstand, f.von_ki || ki_aus_lesepult));
        }
        let andere: Vec<String> = f
            .nennungen
            .iter()
            // bei Fundstellen aus dem Lesepult stehen sie schon in den Angaben
            .filter(|_| f.lesepult.is_none() || !f.original.is_empty())
            .filter(|n| n.person_id != gewaehlt.person_id && n.rolle == "Besitzer")
            .map(NennungDetail::name)
            .collect();
        let gebaeude: Vec<String> = f
            .gebaeude
            .iter()
            .map(|g| match &g.wert_text {
                Some(w) => format!("{} {w}", g.bezeichnung),
                None => g.bezeichnung.clone(),
            })
            .collect();
        let mut abschnitt = column![
            kopf_f,
            row![
                klein(match f.zeilen {
                    Some((v, b)) => trf!(
                        "Zeilen {v}–{b} der Abschrift",
                        "Lines {v}–{b} of the transcript"
                    ),
                    None if f.lesepult.is_some() => String::new(),
                    None => tr!("ohne Zeilenangabe", "no line number").into(),
                })
                .width(Length::Fill),
                bearbeiten
            ]
            .align_y(Alignment::Center),
            if f.lesepult.is_some() && f.original.is_empty() {
                crate::lesepult::angaben(f, gewaehlt.person_id)
            } else {
                originaltext(f, &hell)
            },
        ]
        .spacing(6);
        if !andere.is_empty() {
            abschnitt = abschnitt.push(
                text(trf!(
                    "Ebenfalls genannt: {}",
                    "Also named: {}",
                    andere.join(", ")
                ))
                .size(13)
                .font(stil::SANS)
                .style(stil::text2),
            );
        }
        if !gebaeude.is_empty() {
            abschnitt = abschnitt.push(
                text(trf!("Gebäude: {}", "Buildings: {}", gebaeude.join(", ")))
                    .size(13)
                    .font(stil::SANS)
                    .style(stil::text2),
            );
        }
        if let Some(g) = f.pruefgruende.first().filter(|_| f.status_pruefen) {
            abschnitt = abschnitt.push(
                text(if f.lesepult.is_some() {
                    trf!(
                        "Offen im Lesepult: {}",
                        "Open in Lesepult: {}",
                        anzeige::pruefgrund(
                            &f.pruefgruende
                                .iter()
                                .map(|g| g.strip_prefix("Lesepult: ").unwrap_or(g))
                                .collect::<Vec<_>>()
                                .join("; ")
                        )
                    )
                } else {
                    trf!(
                        "Zu prüfen: {}",
                        "Needs review: {}",
                        anzeige::pruefgrund(&f.pruefgruende.join("; "))
                    )
                })
                .size(12)
                .font(stil::SANS)
                .style(stil::bernstein),
            );
            let _ = g;
        }
        liste = liste.push(crate::ui::linie()).push(abschnitt);
    }
    container(scrollable(liste.padding([16, 18])))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(stil::weiss)
        .into()
}
