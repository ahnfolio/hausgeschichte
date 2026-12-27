//! Kleine Bausteine: Texte, Symbole, Abstände.

use iced::widget::{Text, container, space, svg, text};
use iced::{Color, Element, Length};

use crate::stil;

pub fn t<'a>(s: impl text::IntoFragment<'a>) -> Text<'a> {
    text(s).size(14).font(stil::SANS)
}

pub fn klein<'a>(s: impl text::IntoFragment<'a>) -> Text<'a> {
    text(s).size(12).font(stil::SANS).style(stil::gedaempft)
}

pub fn halbfett<'a>(s: impl text::IntoFragment<'a>, groesse: u32) -> Text<'a> {
    text(s).size(groesse).font(stil::SANS_HALBFETT)
}

pub fn mono<'a>(s: impl text::IntoFragment<'a>) -> Text<'a> {
    text(s).size(12.5).font(stil::MONO)
}

/// Senkrechter Trennstrich in Leisten.
pub fn trenner<'a, M: 'a>(hoehe: f32) -> Element<'a, M> {
    container(space().width(1).height(hoehe))
        .style(stil::trenner)
        .into()
}

/// Waagrechte Linie über die ganze Breite.
pub fn linie<'a, M: 'a>() -> Element<'a, M> {
    container(space().width(Length::Fill).height(1))
        .style(stil::trenner)
        .into()
}

pub fn abstand<'a, M: 'a>(px: f32) -> Element<'a, M> {
    space().width(px).height(px).into()
}

/// Strichsymbol aus einer kleinen SVG-Pfadangabe (24er Raster), eingefärbt.
pub fn symbol<'a>(pfade: &str, groesse: f32, farbe: Color) -> svg::Svg<'a> {
    let code = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">{pfade}</svg>"#
    );
    svg(svg::Handle::from_memory(code.into_bytes()))
        .width(groesse)
        .height(groesse)
        .style(move |_, _| svg::Style { color: Some(farbe) })
}

pub mod pfad {
    pub const HAUS: &str = r#"<path d="M3 11 12 4l9 7"/><path d="M5 10v10h14V10"/>"#;
    pub const KARTE: &str =
        r#"<path d="m9 4-6 2v14l6-2 6 2 6-2V4l-6 2z"/><path d="M9 4v14M15 6v14"/>"#;
    pub const QUELLE: &str = r#"<path d="M5 4h11l3 3v13H5z"/><path d="M9 10h6M9 14h6"/>"#;
    pub const PRUEFEN: &str = r#"<path d="M12 3 2 20h20z"/><path d="M12 10v4M12 17h.01"/>"#;
    pub const PERSON: &str =
        r#"<circle cx="12" cy="8" r="4"/><path d="M4 21c1-4 4-6 8-6s7 2 8 6"/>"#;
    pub const LUPE: &str = r#"<circle cx="11" cy="11" r="7"/><path d="m20 20-4-4"/>"#;
    pub const LUPE_PLUS: &str =
        r#"<circle cx="11" cy="11" r="7"/><path d="m20 20-4-4M8 11h6M11 8v6"/>"#;
    pub const LUPE_MINUS: &str = r#"<circle cx="11" cy="11" r="7"/><path d="m20 20-4-4M8 11h6"/>"#;
    pub const GANZ: &str = r#"<path d="M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5"/>"#;
    pub const ZURUECK: &str = r#"<path d="m15 18-6-6 6-6"/>"#;
    pub const WEITER: &str = r#"<path d="m9 18 6-6-6-6"/>"#;
    pub const UNTEN: &str = r#"<path d="m6 9 6 6 6-6"/>"#;
    pub const RUECKGAENGIG: &str =
        r#"<path d="M9 14 4 9l5-5"/><path d="M4 9h10a6 6 0 0 1 0 12h-3"/>"#;
    pub const WIEDERHOLEN: &str =
        r#"<path d="m15 14 5-5-5-5"/><path d="M20 9H10a6 6 0 0 0 0 12h3"/>"#;
    pub const PLUS: &str = r#"<path d="M12 5v14M5 12h14"/>"#;
    pub const KREUZ: &str = r#"<path d="M6 6l12 12M18 6 6 18"/>"#;
    pub const RASTER: &str = r#"<rect x="4" y="4" width="6" height="6"/><rect x="14" y="4" width="6" height="6"/><rect x="4" y="14" width="6" height="6"/><rect x="14" y="14" width="6" height="6"/>"#;
    pub const TABELLE: &str =
        r#"<rect x="3" y="4" width="18" height="16" rx="1"/><path d="M3 9h18M9 4v16M15 4v16"/>"#;
    pub const HAKEN: &str = r#"<path d="m5 12 5 5 9-10"/>"#;
    pub const PFEIL: &str = r#"<path d="M5 12h14M13 6l6 6-6 6"/>"#;
    pub const STIFT: &str = r#"<path d="M4 20h4L19 9l-4-4L4 16z"/>"#;
    pub const ORDNER: &str = r#"<path d="M3 7h6l2 2h10v10H3z"/>"#;
    pub const EXPORT: &str = r#"<path d="M12 15V4M8 8l4-4 4 4"/><path d="M5 14v6h14v-6"/>"#;
}

/// Woran man bei einer Nennung aus dem Lesepult zweifeln darf.
pub fn lesepult_hinweise(
    haus_vermutet: bool,
    namenshilfe: bool,
    nach_regel: bool,
) -> Vec<&'static str> {
    [
        (
            haus_vermutet,
            "Hausnummer im Lesepult erschlossen, nicht im Eintrag",
        ),
        (
            namenshilfe,
            "Name mit Hilfe dieser Projektdatei gelesen, kein eigener Beleg",
        ),
        (nach_regel, "im Lesepult nur nach Regel zugeordnet"),
    ]
    .into_iter()
    .filter_map(|(gilt, text)| gilt.then_some(text))
    .collect()
}
