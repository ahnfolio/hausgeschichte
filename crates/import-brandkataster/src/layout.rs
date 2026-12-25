//! Die fünf Bücher und der Spaltenaufbau ihrer Abschriften.

use std::sync::LazyLock;

use kern::NeueQuelle;
use regex::Regex;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Buch {
    B1,
    B2,
    B3,
    B4,
    B5,
}

/// Bedeutung einer Nebenspalte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spaltenrolle {
    FortlNr,
    Folio,
    Einschreibung,
    Eintritt,
    Austritt,
    Bemerkung,
    Rechnungsjahr,
    /// B VII 1, Spalte „1-4, 6“: Bedeutung ungeklärt, steht nur im Originaltext.
    Ungeklaert,
}

/// Spalten (0-basiert) einer Abschrift.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub nr: usize,
    /// Namensspalte; `None` in B VII 4, wo Namen und Gebäude in derselben Spalte stehen.
    pub name: Option<usize>,
    pub gebaeude: usize,
    pub wert: usize,
    /// Datumsspalte der Gebäude (nur B VII 4).
    pub datum: Option<usize>,
    pub extra: Vec<(usize, Spaltenrolle)>,
}

impl Layout {
    pub fn spalte(&self, rolle: Spaltenrolle) -> Option<usize> {
        self.extra
            .iter()
            .find(|(_, r)| *r == rolle)
            .map(|(i, _)| *i)
    }
}

static DATEINAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"BVII\s*(\d)").unwrap());

impl Buch {
    pub const ALLE: [Buch; 5] = [Buch::B1, Buch::B2, Buch::B3, Buch::B4, Buch::B5];

    /// Erkennt das Buch am Dateinamen („Brandkataster BVII 4 1817 bis 1871.ods“).
    pub fn aus_dateiname(name: &str) -> Option<Buch> {
        let n: usize = DATEINAME.captures(name)?[1].parse().ok()?;
        Buch::ALLE.get(n.checked_sub(1)?).copied()
    }

    pub fn nummer(self) -> u8 {
        self as u8 + 1
    }

    pub fn signatur(self) -> String {
        format!("B VII {}", self.nummer())
    }

    pub fn zeitraum(self) -> (i32, i32) {
        match self {
            Buch::B1 => (1796, 1805),
            Buch::B2 => (1796, 1804),
            Buch::B3 => (1805, 1817),
            Buch::B4 => (1817, 1871),
            Buch::B5 => (1821, 1840),
        }
    }

    pub fn quelle(self) -> NeueQuelle {
        let (von, bis) = self.zeitraum();
        NeueQuelle {
            titel: format!("Brandkataster {}", self.signatur()),
            typ: Some("Brandkataster".into()),
            signatur: Some(self.signatur()),
            archiv: Some("Gemeindearchiv Zellingen".into()),
            von: Some(von),
            bis: Some(bis),
            bearbeitung: Some("Abschrift".into()),
        }
    }

    pub fn layout(self) -> Layout {
        use Spaltenrolle::*;
        match self {
            Buch::B1 => Layout {
                nr: 0,
                name: Some(2),
                gebaeude: 3,
                wert: 4,
                datum: None,
                extra: vec![(1, Ungeklaert)],
            },
            Buch::B2 => Layout {
                nr: 0,
                name: Some(1),
                gebaeude: 2,
                wert: 3,
                datum: None,
                extra: vec![],
            },
            Buch::B3 => Layout {
                nr: 0,
                name: Some(1),
                gebaeude: 3,
                wert: 4,
                datum: None,
                extra: vec![(2, Einschreibung)],
            },
            Buch::B4 => Layout {
                nr: 0,
                name: None,
                gebaeude: 2,
                wert: 3,
                datum: Some(4),
                extra: vec![(1, FortlNr), (5, Rechnungsjahr)],
            },
            Buch::B5 => Layout {
                nr: 1,
                name: Some(4),
                gebaeude: 2,
                wert: 3,
                datum: None,
                extra: vec![(0, Folio), (5, Eintritt), (6, Austritt), (7, Bemerkung)],
            },
        }
    }
}
