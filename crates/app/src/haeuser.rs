//! Workspace Häuser: Übersicht aller Hausnummern und Hausansicht.

use iced::widget::{
    Column, Space, button, column, container, row, scrollable, stack, text, tooltip,
};
use iced::{Alignment, Element, Length, Padding};
use kern::HausKurz;

use crate::anordnung::{Bereich, Breite, Teil};
use crate::anzeige;
use crate::app::{HausReiter, Message, ProjektTab};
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

fn kachel(h: &HausKurz) -> Element<'_, Message> {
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
            raster = raster.push(kachel(h));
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
use kern::gebaeude::{Schaetzung, WertQuelle, Wertgeschichte};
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

/// Kennzeichen an einer Angabe: Prüfstand, und ob im Lesepult noch etwas offen ist. Was nur dort
/// offen ist, bekommt allein das Kennzeichen des Lesepults.
type Kennzeichen = (Pruefstand, bool);

fn kennzeichen(stand: Pruefstand, lesepult_offen: bool) -> Kennzeichen {
    if lesepult_offen && !stand.ki_offen() {
        (Pruefstand::Geprueft, true)
    } else {
        (stand, lesepult_offen)
    }
}

/// Das gemeinsame Kennzeichen, wenn alle dasselbe tragen: Dann steht es einmal da statt überall.
fn gemeinsames(mut alle: impl Iterator<Item = Kennzeichen>) -> Option<Kennzeichen> {
    let erstes = alle.next()?;
    alle.all(|k| k == erstes).then_some(erstes)
}

fn marken<'a>((stand, lesepult_offen): Kennzeichen) -> impl Iterator<Item = Element<'a, Message>> {
    crate::ki::marke(stand, false)
        .into_iter()
        .chain(lesepult_offen.then(|| crate::lesepult::marke(true)))
}

/// Dieselben Kennzeichen als Worte hinter einer Angabe.
fn marken_text((stand, lesepult_offen): Kennzeichen) -> String {
    let mut worte = Vec::new();
    if lesepult_offen {
        worte.push(tr!("offen im Lesepult", "open in Lesepult"));
    }
    if !stand.text().is_empty() {
        worte.push(stand.text());
    }
    worte.join(" · ")
}

/// Knopf ohne Rahmen in einer Liste: `aktiv` hinterlegt, sonst erst unter der Maus zu sehen.
fn listen_knopf(aktiv: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| button::Style {
        background: match (aktiv, s) {
            (true, _) => Some(stil::HELLBLAU.into()),
            (false, button::Status::Hovered | button::Status::Pressed) => {
                Some(stil::BLAU_GRUND.into())
            }
            _ => None,
        },
        text_color: if aktiv {
            stil::BLAU_DUNKEL
        } else {
            stil::TINTE
        },
        border: stil::rand(iced::Color::TRANSPARENT, 0.0, 6.0),
        ..Default::default()
    }
}

/// Ein Name in einer Liste, dahinter gedämpft Beruf oder Rolle. Ein Klick zeigt die Herkunft.
pub(crate) fn name_knopf<'a>(
    name: String,
    zusatz: Option<String>,
    aktiv: bool,
    ereignis: Option<i64>,
) -> Element<'a, Message> {
    let mut inhalt = row![text(name).size(15).font(stil::SANS_MITTEL)]
        .spacing(8)
        .align_y(Alignment::Center);
    if let Some(z) = zusatz {
        inhalt = inhalt.push(text(z).size(13).font(stil::SANS).style(stil::gedaempft));
    }
    button(inhalt)
        .padding([2, 6])
        .style(listen_knopf(aktiv))
        .on_press_maybe(ereignis.map(Message::NennungWaehlen))
        .into()
}

/// Was nicht dastehen muss, steht beim Darüberfahren.
pub(crate) fn mit_hinweis<'a>(
    inhalt: impl Into<Element<'a, Message>>,
    hinweis: impl text::IntoFragment<'a>,
) -> Element<'a, Message> {
    let hinweis = container(text(hinweis).size(13).font(stil::SANS))
        .max_width(360)
        .padding([8, 10])
        .style(stil::menue);
    tooltip(inhalt, hinweis, tooltip::Position::Bottom)
        .gap(4)
        .into()
}

/// „Nr. 179 ½ (Zählung 1796)“ → „Nr. 179 ½“, aber nur, wenn das Haus hier anders heißt.
fn andere_nummer<'a>(als: Option<&'a str>, nr: &str) -> Option<&'a str> {
    let als = als?;
    let kurz = als.split(" (").next().unwrap_or(als);
    (kurz.strip_prefix("Nr. ").unwrap_or(kurz) != nr).then_some(kurz)
}

fn namen<'a>(q: &'a QuelleImHaus, gewaehlt: Option<i64>) -> Element<'a, Message> {
    let mut reihe = row![].spacing(4).align_y(Alignment::Center);
    let mut irgendwer = false;
    let fundstellen = q.fundstellen.iter().filter(|f| f.zaehlt());
    for f in fundstellen {
        let genannt: Vec<&NennungDetail> = f
            .nennungen
            .iter()
            .filter(|n| n.rolle != "Eintritt" && n.rolle != "Austritt")
            .collect();
        if genannt.is_empty() {
            continue;
        }
        if irgendwer {
            reihe = reihe.push(text("|").size(14).style(stil::gedaempft));
        }
        irgendwer = true;
        for (i, n) in genannt.iter().enumerate() {
            if i > 0 {
                reihe = reihe.push(text("›").size(14).style(stil::gedaempft));
            }
            let zusatz = match n.rolle.as_str() {
                "Besitzer" => n.zusatz.clone(),
                rolle => Some(format!(
                    "{}{}",
                    anzeige::rolle(rolle),
                    n.jahr.map(|j| format!(" {j}")).unwrap_or_default()
                )),
            };
            reihe = reihe.push(name_knopf(
                n.name(),
                zusatz,
                gewaehlt == Some(n.person_id),
                Some(n.ereignis_id),
            ));
        }
    }
    if !irgendwer {
        reihe = reihe.push(
            container(klein(tr!("keine Besitzer genannt", "no owners named"))).padding([2, 6]),
        );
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
    reihe.wrap().vertical_spacing(4).into()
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
        (None, None, Some(g), _) => (spanne(g), false),
        (None, None, None, Some(z)) => (spanne(z), true),
        _ => (String::new(), true),
    }
}

/// Beschriftung eines Belegs, etwa „B VII 5 · Eintritt 1828“ oder „B VII 1 als Nr. 179 ½“. Mit
/// `einziger` steht das Jahr schon links.
fn beleg_text(b: &Beleg, nr: &str, einziger: bool, mit_kennzeichen: bool) -> String {
    let mut s = b.quelle.clone();
    if let Some(als) = andere_nummer(b.als.as_deref(), nr) {
        s.push_str(&trf!(" als {als}", " as {als}"));
    }
    let jahr = b.jahr.map(|j| j.to_string());
    let zusatz = match (b.rolle.as_str(), jahr) {
        ("Besitzer", j) => j.filter(|_| !einziger),
        (rolle, Some(j)) => Some(format!("{} {j}", anzeige::rolle(rolle))),
        (rolle, None) => Some(anzeige::rolle(rolle).to_string()),
    };
    if let Some(z) = zusatz {
        s.push_str(&format!(" · {z}"));
    }
    if mit_kennzeichen {
        let k = marken_text(kennzeichen(b.pruefstand, b.lesepult_offen));
        if !k.is_empty() {
            s.push_str(&format!(" · {k}"));
        }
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

/// Reiter „Besitzer“: eine Zeile je Stufe (gemeinsame Besitzer zusammen, „und“) mit Jahren,
/// Namen und Quellen. Eine ausdrücklich genannte Nachfolge ohne eigenes Jahr steht als „danach“ da.
/// Mit `schmal` stehen die Quellen unter den Namen statt daneben.
fn besitzer<'a>(
    nr: &str,
    folge: &[Besitzer],
    auswahl: Option<i64>,
    person: Option<i64>,
    schmal: bool,
) -> Element<'a, Message> {
    let mut liste = column![];
    for (i, stufe) in kern::folge::stufen(folge).into_iter().enumerate() {
        let erster = &stufe[0];
        let (mut jahre, mut gedaempft) = stufe_jahre(stufe);
        let ohne_jahr = stufe
            .iter()
            .all(|b| b.ab.is_none() && b.bis.is_none() && b.genannt.is_none());
        if erster.nachfolger && ohne_jahr {
            jahre = tr!("danach", "then").into();
            gedaempft = true;
        }
        // Jahre aus der Quelle halbfett, der bloße Zeitraum der Quelle gedämpft
        let jahre = text(jahre).size(14);
        let jahre: Element<'a, Message> = if !gedaempft {
            jahre.font(stil::SANS_HALBFETT).into()
        } else {
            let grund = if erster.nachfolger && ohne_jahr {
                tr!("Nachfolger, ohne Jahr", "Successor, no year")
            } else {
                tr!("Zeitraum der Quelle", "Period of the source")
            };
            mit_hinweis(jahre.font(stil::SANS).style(stil::gedaempft), grund)
        };
        let mut namen = row![].spacing(4).align_y(Alignment::Center);
        for (j, b) in stufe.iter().enumerate() {
            if j > 0 {
                namen = namen.push(klein(tr!("und", "and")));
            }
            namen = namen.push(name_knopf(
                b.name.clone(),
                (!b.berufe.is_empty()).then(|| b.berufe.join(", ")),
                false,
                b.belege.first().map(|x| x.ereignis_id),
            ));
        }
        let belege: Vec<&Beleg> = stufe.iter().flat_map(|b| &b.belege).collect();
        let gemeinsam = gemeinsames(
            belege
                .iter()
                .map(|b| kennzeichen(b.pruefstand, b.lesepult_offen)),
        );
        if let Some(k) = gemeinsam {
            for m in marken(k) {
                namen = namen.push(m);
            }
        }
        let mut quellen = row![].spacing(6);
        for beleg in &belege {
            let beschriftung = beleg_text(beleg, nr, belege.len() == 1, gemeinsam.is_none());
            let knopf = button(text(beschriftung).size(13).font(stil::SANS))
                .padding([1, 6])
                .style(listen_knopf(auswahl == Some(beleg.ereignis_id)))
                .on_press(Message::NennungWaehlen(beleg.ereignis_id));
            quellen = quellen
                .push(tooltip(knopf, beleg_vorschau(beleg), tooltip::Position::Bottom).gap(4));
        }
        if i > 0 {
            liste = liste.push(trennlinie());
        }
        // die Knöpfe haben innen Rand; ihr Text soll unter der Überschrift der Spalte stehen
        let buendig = Padding::ZERO.left(-6.0);
        let (namen, quellen) = (
            container(namen.wrap().vertical_spacing(4)).padding(buendig),
            container(quellen.wrap().vertical_spacing(4)).padding(buendig),
        );
        let zeile = if schmal {
            row![
                container(jahre).width(SCHMAL_LINKS).padding([3, 0]),
                column![namen, quellen].spacing(2).width(Length::Fill),
            ]
        } else {
            row![
                container(jahre).width(JAHRE_BREITE),
                namen.width(Length::FillPortion(3)),
                quellen.width(Length::FillPortion(2)),
            ]
            .align_y(Alignment::Center)
        };
        let aktiv = person.is_some_and(|id| stufe.iter().any(|b| b.person_ids.contains(&id)));
        liste = liste.push(
            button(zeile.spacing(18).width(Length::Fill))
                .padding([9, RAND_INNEN])
                .width(Length::Fill)
                .style(listen_knopf(aktiv))
                .on_press_maybe(
                    belege
                        .first()
                        .map(|b| Message::NennungWaehlen(b.ereignis_id)),
                ),
        );
    }
    liste.into()
}

/// Linie zwischen zwei Zeilen, so breit wie deren Inhalt.
fn trennlinie<'a>() -> Element<'a, Message> {
    container(crate::ui::linie())
        .padding([0, RAND_INNEN])
        .into()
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
        .map(|l| format!("{} · ", erster_gross(l)))
        .unwrap_or_default();
    if quellen.is_empty() && !crate::lesepult::nur_kirchenbuecher(h) {
        trf!(
            "{lage}Bisher nur im Lesepult genannt",
            "{lage}So far only named in Lesepult"
        )
    } else if quellen.is_empty() && !h.quellen.is_empty() {
        trf!(
            "{lage}Bisher nur aus Kirchenbüchern bekannt",
            "{lage}So far only known from church registers"
        )
    } else {
        trf!(
            "{lage}Genannt {} in {} {}",
            "{lage}Named {} in {} {}",
            match (jahre.iter().min(), jahre.iter().max()) {
                (Some(x), Some(y)) => trf!("von {x} bis {y}", "from {x} to {y}"),
                _ => tr!("ohne Jahr", "no year").into(),
            },
            quellen.len(),
            if quellen.len() == 1 {
                tr!("Quelle", "source")
            } else {
                tr!("Quellen", "sources")
            }
        )
    }
}

/// Die Stellen dieses Hauses, die hier zu prüfen sind (was nur im Lesepult offen ist, nicht).
fn zu_pruefen(h: &HausAnsicht) -> Vec<&FundstelleDetail> {
    h.quellen
        .iter()
        .flat_map(|q| &q.fundstellen)
        .filter(|f| kennzeichen(f.pruefstand, f.lesepult_offen()).0 != Pruefstand::Geprueft)
        .collect()
}

/// „1 Stelle prüfen“ und wohin ein Klick führt: zur ersten Stelle, danach jeweils zur nächsten.
fn pruefen_ziel(p: &ProjektTab, h: &HausAnsicht) -> Option<(String, Message)> {
    let stellen = zu_pruefen(h);
    let nennt = |f: &FundstelleDetail, e: i64| f.nennungen.iter().any(|n| n.ereignis_id == e);
    let jetzt = p
        .auswahl
        .and_then(|e| stellen.iter().position(|f| nennt(f, e)));
    let naechste = stellen.get(jetzt.map_or(0, |i| (i + 1) % stellen.len()))?;
    let ziel = match naechste.nennungen.first() {
        Some(n) => Message::NennungWaehlen(n.ereignis_id),
        // ohne Namen gibt es keine Herkunft zu zeigen
        None => Message::FundstelleBearbeiten(naechste.id),
    };
    let beschriftung = match stellen.len() {
        1 => tr!("1 Stelle prüfen", "Review 1 passage").into(),
        n => trf!("{n} Stellen prüfen", "Review {n} passages"),
    };
    Some((beschriftung, ziel))
}

/// Die Reiter dieses Hauses; was leer wäre, fehlt.
fn reiter(h: &HausAnsicht) -> Vec<(HausReiter, &'static str)> {
    let mut da = Vec::new();
    if !h.besitzerfolge().is_empty() || h.quellen.is_empty() {
        da.push((HausReiter::Besitzer, tr!("Besitzer", "Owners")));
    }
    if !kern::wertgeschichte(h).ist_leer() {
        let name = tr!("Gebäude und Werte", "Buildings and values");
        da.push((HausReiter::Werte, name));
    }
    if !h.quellen.is_empty() {
        da.push((HausReiter::Quellen, tr!("Quellen", "Sources")));
    }
    da
}

/// Ein Haus: oben fest Nummer und Reiter, darunter der gewählte. Groß im Bereich Häuser, `schmal`
/// neben der Karte.
fn ansicht<'a>(p: &'a ProjektTab, h: &'a HausAnsicht, schmal: bool) -> Element<'a, Message> {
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
                .on_press(if schmal {
                    Message::KarteHaus(nr.clone())
                } else {
                    Message::HausOeffnen(nr.clone())
                })
        })
    };
    let pruefen = pruefen_ziel(p, h);
    let mut rechts = row![].spacing(8).align_y(Alignment::Center);
    if schmal {
        rechts = rechts
            .push(
                button(t(tr!("Groß öffnen", "Open in full")))
                    .padding([5, 10])
                    .style(stil::knopf)
                    .on_press(Message::KarteHausGross),
            )
            .push(
                button(crate::ui::symbol(crate::ui::pfad::KREUZ, 16.0, stil::TEXT2))
                    .padding(6)
                    .style(stil::flach)
                    .on_press(Message::KarteHausZu),
            );
    } else {
        if let Some((beschriftung, ziel)) = pruefen.clone() {
            rechts = rechts.push(
                button(halbfett(beschriftung, 14))
                    .padding([5, 11])
                    .style(pruefen_knopf)
                    .on_press(ziel),
            );
        }
        rechts = rechts.push(auf_der_karte(p, h));
    }
    let kopf = row![
        // im schmalen Fenster rutschen die Nachbarn unter die Nummer
        container(
            row![
                halbfett(
                    trf!("Haus {}", "House {}", h.nr),
                    if schmal { 24 } else { 28 }
                ),
                row![
                    nachbar(&h.vorher, crate::ui::pfad::ZURUECK, true),
                    nachbar(&h.nachher, crate::ui::pfad::WEITER, false),
                ]
                .spacing(6),
            ]
            .spacing(18)
            .align_y(Alignment::Center)
            .wrap()
            .vertical_spacing(6)
        )
        .width(Length::Fill),
        rechts,
    ]
    .spacing(8)
    .align_y(Alignment::Start);

    let mut satz = row![
        text(zusammenfassung(h))
            .size(14)
            .font(stil::SANS)
            .style(stil::text2)
    ]
    .spacing(16)
    .align_y(Alignment::Center);
    for z in crate::zaehlungen::bestaetigte(h) {
        satz = satz.push(z);
    }
    if schmal && let Some((beschriftung, ziel)) = pruefen {
        satz = satz.push(
            button(
                text(beschriftung)
                    .size(14)
                    .font(stil::SANS_MITTEL)
                    .style(stil::bernstein),
            )
            .padding(0)
            .style(stil::flach)
            .on_press(ziel),
        );
    }
    let mut oben = column![kopf, satz.wrap().vertical_spacing(4)].spacing(5);
    if schmal {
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
    }
    for frage in crate::zaehlungen::fragen(h) {
        oben = oben.push(frage);
    }

    let da = reiter(h);
    // Die Wahl gilt weiter, auch wenn dieses Haus den Reiter nicht hat.
    let gewaehlt = da
        .iter()
        .map(|r| r.0)
        .find(|r| *r == p.haus_reiter)
        .or(da.first().map(|r| r.0))
        .unwrap_or_default();
    let mut leiste = row![].spacing(24);
    for (r, name) in da {
        leiste = leiste.push(reiter_knopf(name, r, r == gewaehlt));
    }
    let seite: u16 = if schmal { 20 } else { 40 };
    let kopf = container(column![oben, leiste].spacing(if schmal { 8 } else { 12 })).padding(
        Padding::ZERO
            .top(if schmal { 16 } else { 20 })
            .horizontal(f32::from(seite)),
    );

    let person = p
        .auswahl
        .and_then(|e| person_der_auswahl(h, e))
        .map(|n| n.person_id);
    let inhalt = match gewaehlt {
        HausReiter::Besitzer if h.besitzerfolge().is_empty() => {
            container(klein(tr!("keine Besitzer genannt", "no owners named")))
                .padding([8, RAND_INNEN])
                .into()
        }
        HausReiter::Besitzer => besitzer(&h.nr, &h.besitzerfolge(), p.auswahl, person, schmal),
        HausReiter::Werte => werte(&kern::wertgeschichte(h), schmal),
        HausReiter::Quellen => quellen(h, person, schmal),
    };
    column![
        kopf,
        crate::ui::linie(),
        scrollable(container(container(inhalt).max_width(1144)).padding([12, seite - RAND_INNEN]))
            .width(Length::Fill)
            .height(Length::Fill),
    ]
    .into()
}

/// Gelber Knopf für das, was auf den Menschen wartet, wie „34 zu prüfen“ oben rechts.
fn pruefen_knopf(_: &Theme, s: button::Status) -> button::Style {
    button::Style {
        background: Some(stil::BERNSTEIN_GRUND.into()),
        text_color: stil::BERNSTEIN,
        border: stil::rand(
            match s {
                button::Status::Hovered | button::Status::Pressed => stil::BERNSTEIN_PUNKT,
                _ => stil::BERNSTEIN_GRUND,
            },
            1.0,
            6.0,
        ),
        ..Default::default()
    }
}

/// Ein Reiter: der gewählte halbfett und unterstrichen.
fn reiter_knopf<'a>(name: &'static str, r: HausReiter, an: bool) -> Element<'a, Message> {
    let beschriftung = text(name)
        .size(15)
        .font(if an { stil::SANS_HALBFETT } else { stil::SANS })
        .style(if an { stil::text2 } else { stil::gedaempft });
    let strich = container(Space::new().width(Length::Fill).height(3)).style(move |_| {
        iced::widget::container::Style {
            background: an.then(|| stil::BLAU.into()),
            ..Default::default()
        }
    });
    button(stack![
        container(beschriftung).padding(Padding::ZERO.top(4).bottom(11)),
        container(strich)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(iced::alignment::Vertical::Bottom),
    ])
    .padding(0)
    .style(stil::flach)
    .on_press(Message::HausReiterWaehlen(r))
    .into()
}

/// Das Haus neben der Karte: dasselbe wie in [`haus`], enger gesetzt. Ein Klick auf einen Namen
/// zeigt an derselben Stelle, woher er stammt.
pub fn neben_der_karte<'a>(p: &'a ProjektTab, h: &'a HausAnsicht) -> Element<'a, Message> {
    if let Some(n) = p.auswahl.and_then(|e| person_der_auswahl(h, e)) {
        return herkunft(p, h, n, true);
    }
    container(ansicht(p, h, true))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(stil::weiss)
        .into()
}

/// Ansicht eines Hauses mit Reitern, rechts die Herkunft der gewählten Nennung.
pub fn haus<'a>(p: &'a ProjektTab, h: &'a HausAnsicht) -> Vec<Teil<'a>> {
    let mut teile = vec![Teil::mitte(tr!("Haus", "House"), ansicht(p, h, false))];
    if let Some(n) = p.auswahl.and_then(|e| person_der_auswahl(h, e)) {
        teile.push(Teil::neu(
            Bereich::Daneben,
            "herkunft",
            tr!("Herkunft", "Provenance"),
            Breite::Anteil(0.4, 320.0, 460.0),
            herkunft(p, h, n, false),
        ));
    }
    teile
}

/// Reiter „Quellen“: was jede Quelle nennt, groß mit Zeitleiste; darunter, was das Haus nennt,
/// aber keinen Besitz belegt.
fn quellen<'a>(h: &'a HausAnsicht, person: Option<i64>, schmal: bool) -> Element<'a, Message> {
    let (a, b) = achse(h);
    let zaehlende = zaehlende_quellen(h);
    let mut seite = column![].spacing(20);
    if !zaehlende.is_empty() {
        let mut tabelle = column![];
        if !schmal {
            tabelle = tabelle.push(
                row![
                    Space::new().width(QUELLE_BREITE),
                    container(leiste((a, b), None, Vec::new(), true)).width(Length::FillPortion(5)),
                    Space::new().width(Length::FillPortion(6)),
                ]
                .spacing(18)
                .align_y(Alignment::Center)
                .padding([6, RAND_INNEN]),
            );
        }
        for (i, q) in zaehlende.into_iter().enumerate() {
            let mut name = column![halbfett(signatur(q), 14), klein(zeitraum(q))];
            if let Some(nr) = andere_nummer(q.als.as_deref(), &h.nr) {
                name = name.push(klein(trf!("als {nr}", "as {nr}")));
            }
            let genannt = container(namen(q, person)).padding(Padding::ZERO.left(-6.0));
            let zeile = if schmal {
                row![name.width(SCHMAL_LINKS), genannt.width(Length::Fill)]
            } else {
                let punkte: Vec<i32> = q
                    .fundstellen
                    .iter()
                    .filter(|f| f.zaehlt())
                    .flat_map(|f| &f.nennungen)
                    .filter_map(|n| n.jahr)
                    .collect();
                let balken = q.quelle.von.zip(q.quelle.bis.or(q.quelle.von));
                row![
                    name.width(QUELLE_BREITE),
                    container(leiste((a, b), balken, punkte, false)).width(Length::FillPortion(5)),
                    genannt.width(Length::FillPortion(6)),
                ]
            };
            if i > 0 || !schmal {
                tabelle = tabelle.push(trennlinie());
            }
            tabelle = tabelle.push(
                zeile
                    .spacing(18)
                    .align_y(Alignment::Center)
                    .padding([9, RAND_INNEN]),
            );
        }
        seite = seite.push(tabelle);
    }
    seite.extend(crate::lesepult::genannt(h, person)).into()
}

/// Innerer Rand der Zeilen: Die Farbe der gewählten Zeile reicht so weit über den Text hinaus.
const RAND_INNEN: u16 = 12;
const JAHRE_BREITE: f32 = 130.0;
const QUELLE_BREITE: f32 = 110.0;
/// Linke Spalte neben der Karte.
const SCHMAL_LINKS: f32 = 96.0;
/// Breite der ersten Spalte (Gebäude) und einer Quellenspalte der Wertgeschichte.
const WERT_GEBAEUDE_BREITE: f32 = 170.0;
const WERT_SPALTE_BREITE: f32 = 132.0;

fn gulden(n: i64) -> String {
    let aus = anzeige::tausender(n.unsigned_abs());
    if n < 0 { format!("-{aus}") } else { aus }
}

/// Ein Wert, wie er in der Quelle steht: lesbar als Zahl, mit Bruch oder Komma im Wortlaut,
/// unlesbar als Wortlaut (zweiter Teil `true`).
fn wert_anzeige(s: &Schaetzung) -> (String, bool) {
    match (s.wert, s.text.as_deref()) {
        (Some(_), Some(t)) if t.chars().any(|c| "/,½¼¾⅓⅔⅛".contains(c)) => {
            (t.to_string(), false)
        }
        (Some(w), _) => (gulden(w), false),
        (None, Some(t)) => (t.to_string(), true),
        (None, None) => (tr!("ohne Wert", "no value").into(), true),
    }
}

/// Die Schätzungen eines Gebäudes in einer Quelle als Text.
struct Wert {
    /// „400 → 550“
    text: String,
    /// Jahre, die nicht schon über der Spalte stehen.
    jahre: String,
    /// Nicht lesbar oder zählt noch nicht.
    unklar: bool,
    kennzeichen: Option<Kennzeichen>,
}

fn wert(schaetzungen: &[Schaetzung], spalten_jahr: Option<i32>) -> Wert {
    let teile: Vec<(String, bool)> = schaetzungen.iter().map(wert_anzeige).collect();
    let mut jahre: Vec<String> = schaetzungen
        .iter()
        .filter_map(|s| s.jahr)
        .filter(|j| Some(*j) != spalten_jahr)
        .map(|j| j.to_string())
        .collect();
    jahre.dedup();
    let alle = || {
        schaetzungen
            .iter()
            .map(|s| kennzeichen(s.pruefstand, s.lesepult_offen))
    };
    Wert {
        unklar: teile.iter().any(|t| t.1) || schaetzungen.iter().any(|s| !s.pruefstand.zaehlt()),
        text: teile
            .into_iter()
            .map(|t| t.0)
            .collect::<Vec<_>>()
            .join(" → "),
        jahre: jahre.join(" → "),
        kennzeichen: alle().find(|k| *k != Kennzeichen::default()),
    }
}

/// Eine Quelle der Wertgeschichte zum Anzeigen.
struct Spalte {
    name: String,
    /// Jahr der Schätzung, ohne Datum der Zeitraum der Quelle.
    zeit: String,
    summe: String,
    /// Warum etwas in der Summe fehlt.
    luecke: Option<&'static str>,
    /// Gilt für alle Werte der Quelle.
    kennzeichen: Option<Kennzeichen>,
}

fn spalte(w: &Wertgeschichte, i: usize) -> Spalte {
    let q = &w.quellen[i];
    let mut zeit = match (q.jahr, q.von, q.bis) {
        (Some(j), ..) => j.to_string(),
        (None, Some(a), Some(b)) if a != b => format!("{a}–{b}"),
        (None, Some(a), _) => a.to_string(),
        _ => String::new(),
    };
    if q.abschrift {
        zeit = trf!("{zeit} Abschrift", "{zeit} copy").trim().to_string();
    }
    let mut summe = q
        .summe
        .iter()
        .map(|s| gulden(*s))
        .collect::<Vec<_>>()
        .join(" → ");
    if ohne_summe(q) {
        summe = "–".into();
    } else if !q.vollstaendig {
        summe.push_str(" *");
    }
    let alle = w
        .zeilen
        .iter()
        .flat_map(|z| &z.werte[i])
        .map(|s| kennzeichen(s.pruefstand, s.lesepult_offen));
    Spalte {
        name: q.name.clone(),
        zeit,
        summe,
        luecke: (!q.vollstaendig).then(|| {
            if q.unsicher {
                tr!(
                    "Unsichere Werte zählen erst nach dem Prüfen mit",
                    "Uncertain values only count once reviewed"
                )
            } else {
                tr!(
                    "Ein Gebäude hat keinen lesbaren Wert",
                    "One building has no readable value"
                )
            }
        }),
        kennzeichen: gemeinsames(alle),
    }
}

/// Die Summe einer Quelle, beim Darüberfahren der Grund für eine Lücke.
fn summe_zeigen<'a>(s: &Spalte, summe: String) -> Element<'a, Message> {
    let summe = halbfett(summe, 14);
    match s.luecke {
        Some(grund) => mit_hinweis(summe, grund),
        None => summe.into(),
    }
}

/// Alles ist noch unsicher, es gibt nichts zusammenzuzählen.
fn ohne_summe(q: &WertQuelle) -> bool {
    q.unsicher && q.summe.iter().all(|s| *s == 0)
}

/// Reiter „Gebäude und Werte“: je Gebäude die Versicherungswerte über die Quellen und die Summe
/// je Quelle. Nur Werte, die in den Quellen stehen.
fn werte<'a>(w: &Wertgeschichte, schmal: bool) -> Element<'a, Message> {
    if schmal {
        werte_je_quelle(w)
    } else {
        werte_tabelle(w)
    }
}

fn werte_tabelle<'a>(w: &Wertgeschichte) -> Element<'a, Message> {
    let zelle = |inhalt: Column<'a, Message>| {
        inhalt
            .width(WERT_SPALTE_BREITE)
            .align_x(Alignment::End)
            .spacing(1)
    };
    let spalten: Vec<Spalte> = (0..w.quellen.len()).map(|i| spalte(w, i)).collect();
    let mut kopf =
        row![klein(tr!("Werte in Gulden", "Values in gulden")).width(WERT_GEBAEUDE_BREITE)]
            .align_y(Alignment::Start)
            .padding([6, RAND_INNEN]);
    for s in &spalten {
        let mut c = column![halbfett(s.name.clone(), 14)];
        if !s.zeit.is_empty() {
            c = c.push(klein(s.zeit.clone()));
        }
        kopf = kopf.push(zelle(c.extend(s.kennzeichen.into_iter().flat_map(marken))));
    }
    let mut tabelle = column![kopf];
    for z in &w.zeilen {
        let mut r = row![t(z.gebaeude.clone()).width(WERT_GEBAEUDE_BREITE)]
            .align_y(Alignment::Center)
            .padding([9, RAND_INNEN]);
        for ((werte, q), s) in z.werte.iter().zip(&w.quellen).zip(&spalten) {
            if werte.is_empty() {
                r = r.push(zelle(column![t("·").style(stil::gedaempft)]));
                continue;
            }
            let wert = wert(werte, q.jahr);
            let mut c = column![t(wert.text).style(if wert.unklar {
                stil::bernstein
            } else {
                stil::text2
            })];
            if !wert.jahre.is_empty() {
                c = c.push(klein(wert.jahre));
            }
            // was für die ganze Spalte gilt, steht schon oben
            if let Some(k) = wert.kennzeichen.filter(|_| s.kennzeichen.is_none()) {
                c = c.push(klein(marken_text(k)).style(if k.1 || !k.0.zaehlt() {
                    stil::bernstein
                } else {
                    stil::gedaempft
                }));
            }
            r = r.push(zelle(c));
        }
        tabelle = tabelle.push(trennlinie()).push(r);
    }
    let mut summe = row![halbfett(tr!("Summe", "Total"), 14).width(WERT_GEBAEUDE_BREITE)]
        .padding([9, RAND_INNEN]);
    for s in spalten {
        summe = summe.push(zelle(column![summe_zeigen(&s, s.summe.clone())]));
    }
    let strich = container(Space::new().width(Length::Fill).height(2)).style(|_| {
        iced::widget::container::Style {
            background: Some(stil::RAND.into()),
            ..Default::default()
        }
    });
    let breite = WERT_GEBAEUDE_BREITE
        + w.quellen.len() as f32 * WERT_SPALTE_BREITE
        + 2.0 * f32::from(RAND_INNEN);
    scrollable(
        tabelle
            .push(container(strich).padding([0, RAND_INNEN]))
            .push(summe)
            .width(breite),
    )
    .direction(scrollable::Direction::Horizontal(
        scrollable::Scrollbar::new().width(4).scroller_width(4),
    ))
    .into()
}

/// Neben der Karte ist für Spalten kein Platz: eine Zeile je Quelle.
fn werte_je_quelle<'a>(w: &Wertgeschichte) -> Element<'a, Message> {
    let mut liste = column![];
    for (i, q) in w.quellen.iter().enumerate() {
        let s = spalte(w, i);
        let mut gebaeude = row![].spacing(14).align_y(Alignment::Center);
        for z in w.zeilen.iter().filter(|z| !z.werte[i].is_empty()) {
            let wert = wert(&z.werte[i], q.jahr);
            let mut zeile = format!("{} {}", z.gebaeude, wert.text);
            if !wert.jahre.is_empty() {
                zeile.push_str(&format!(" ({})", wert.jahre));
            }
            if let Some(k) = wert.kennzeichen.filter(|_| s.kennzeichen.is_none()) {
                zeile.push_str(&format!(" · {}", marken_text(k)));
            }
            gebaeude = gebaeude.push(t(zeile).style(if wert.unklar {
                stil::bernstein
            } else {
                stil::text2
            }));
        }
        for m in s.kennzeichen.into_iter().flat_map(marken) {
            gebaeude = gebaeude.push(m);
        }
        if i > 0 {
            liste = liste.push(trennlinie());
        }
        let summe = summe_zeigen(
            &s,
            if ohne_summe(q) {
                s.summe.clone()
            } else {
                trf!("{} Gulden", "{} gulden", s.summe)
            },
        );
        liste = liste.push(
            row![
                column![halbfett(s.name, 14), klein(s.zeit)].width(SCHMAL_LINKS),
                container(gebaeude.wrap().vertical_spacing(4)).width(Length::Fill),
                summe,
            ]
            .spacing(18)
            .align_y(Alignment::Center)
            .padding([9, RAND_INNEN]),
        );
    }
    liste.into()
}

/// Knopf „Auf der Karte“, wenn das Haus eine Fläche in einem Plan hat.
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
                t(tr!("Auf der Karte", "On the map"))
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        )
        .padding([5, 11])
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
    // eine bestätigte andere Nummer ist dasselbe Haus
    let dasselbe = |id: i64| {
        id == h.haus_id
            || h.zuordnungen
                .iter()
                .any(|z| z.haus_id == id && z.status == kern::ZuordnungsStatus::Sicher)
    };
    let andere: Vec<&kern::NennungenImHaus> = a
        .haeuser
        .iter()
        .filter(|x| x.haus.as_ref().is_none_or(|k| !dasselbe(k.haus_id)))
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
    schmal: bool,
) -> Element<'a, Message> {
    let mut fundstellen: Vec<&FundstelleDetail> = h
        .quellen
        .iter()
        .flat_map(|q| &q.fundstellen)
        .filter(|f| {
            f.nennungen
                .iter()
                .any(|n| n.person_id == gewaehlt.person_id)
        })
        .collect();
    // zuerst die angeklickte Stelle, die übrigen in der Reihenfolge der Quellen
    fundstellen.sort_by_key(|f| !f.nennungen.iter().any(|n| Some(n.ereignis_id) == p.auswahl));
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
        "{}in {} {} genannt",
        "{}named in {} {}",
        if berufe.is_empty() {
            String::new()
        } else {
            format!("{} · ", berufe.join(", "))
        },
        fundstellen.len(),
        if fundstellen.len() == 1 {
            tr!("Fundstelle", "source entry")
        } else {
            tr!("Fundstellen", "source entries")
        }
    );
    let name = column![
        halbfett(gewaehlt.name(), 19),
        text(unterzeile)
            .size(14)
            .font(stil::SANS)
            .style(stil::text2)
    ]
    .spacing(3);
    let kopf: Element<'a, Message> = if schmal {
        // neben der Karte steht die Herkunft an der Stelle des Hauses
        let zurueck = button(
            row![
                crate::ui::symbol(crate::ui::pfad::ZURUECK, 14.0, stil::TINTE),
                t(trf!("Haus {}", "House {}", h.nr))
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([5, 10])
        .style(stil::knopf)
        .on_press(Message::HerkunftSchliessen);
        column![zurueck, name].spacing(12).into()
    } else {
        row![
            name.width(Length::Fill),
            button(crate::ui::symbol(crate::ui::pfad::KREUZ, 16.0, stil::TEXT2))
                .padding(6)
                .style(stil::flach)
                .on_press(Message::HerkunftSchliessen),
        ]
        .align_y(Alignment::Start)
        .into()
    };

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
        let titel = halbfett(format!("{}, {}", f.quelle_titel, f.angabe), 14);
        let titel: Element<'a, Message> = match f.zeilen {
            Some((v, b)) => mit_hinweis(
                titel,
                trf!(
                    "Zeilen {v}–{b} der Abschrift",
                    "Lines {v}–{b} of the transcript"
                ),
            ),
            None => titel.into(),
        };
        let mut kopf_f = row![container(titel).width(Length::Fill)]
            .spacing(8)
            .align_y(Alignment::Center);
        let bearbeiten = button(
            row![
                crate::ui::symbol(crate::ui::pfad::STIFT, 13.0, stil::TINTE),
                text(tr!("Bearbeiten", "Edit")).size(13).font(stil::SANS)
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
            // sonst stehen sie schon im Wortlaut oder in den Angaben
            .filter(|_| f.lesepult.is_none() && f.original.is_empty())
            .filter(|n| n.person_id != gewaehlt.person_id && n.rolle == "Besitzer")
            .map(NennungDetail::name)
            .collect();
        let gebaeude: Vec<String> = f
            .gebaeude
            .iter()
            .filter(|_| f.original.is_empty())
            .map(|g| match &g.wert_text {
                Some(w) => format!("{} {w}", g.bezeichnung),
                None => g.bezeichnung.clone(),
            })
            .collect();
        kopf_f = kopf_f.push(bearbeiten);
        let mut abschnitt = column![kopf_f].spacing(6);
        if f.status_pruefen && !f.pruefgruende.is_empty() {
            let gruende: Vec<&str> = f
                .pruefgruende
                .iter()
                .map(|g| match f.lesepult {
                    Some(_) => g.strip_prefix("Lesepult: ").unwrap_or(g),
                    None => g,
                })
                .collect();
            let grund = anzeige::pruefgrund(&gruende.join("; "));
            abschnitt = abschnitt.push(
                text(if f.lesepult.is_some() {
                    trf!("Offen im Lesepult: {grund}", "Open in Lesepult: {grund}")
                } else {
                    trf!("Zu prüfen: {grund}", "Needs review: {grund}")
                })
                .size(13)
                .font(stil::SANS)
                .style(stil::bernstein),
            );
        }
        abschnitt = abschnitt.push(if f.lesepult.is_some() && f.original.is_empty() {
            crate::lesepult::angaben(f, gewaehlt.person_id)
        } else {
            originaltext(f, &hell)
        });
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
        liste = liste.push(crate::ui::linie()).push(abschnitt);
    }
    container(scrollable(liste.padding([16, 18])))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(stil::weiss)
        .into()
}
