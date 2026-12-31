//! Wie die Bereiche einer Sicht stehen und welche ein eigenes Fenster haben, wie es in
//! `einstellungen.json` steht. Es gilt für alle Projekte auf diesem Rechner.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};

/// Ein Bereich an seiner üblichen Stelle; was er zeigt, hängt von der Sicht ab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Bereich {
    /// Auswahl links: Liste des Plans, der Quellen, der Prüffälle.
    Liste,
    /// Das Eigentliche: Karte, Quelle, Fundstelle, Haus.
    Mitte,
    /// Was dazugehört: Werkzeug, Haus zur Karte, Prüfgrund, Herkunft.
    Daneben,
}

impl Bereich {
    pub const ALLE: [Bereich; 3] = [Bereich::Liste, Bereich::Mitte, Bereich::Daneben];
}

/// Eine Ansicht mit eigener Anordnung.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sicht {
    Karte,
    KarteBearbeiten,
    Quellen,
    Pruefen,
    Haus,
}

impl Sicht {
    pub fn bereiche(self) -> &'static [Bereich] {
        use Bereich::{Daneben, Liste, Mitte};
        match self {
            Sicht::Karte | Sicht::Haus => &[Mitte, Daneben],
            Sicht::KarteBearbeiten | Sicht::Pruefen => &[Liste, Mitte, Daneben],
            Sicht::Quellen => &[Liste, Mitte],
        }
    }

    pub fn standard(self) -> Anordnung {
        Anordnung {
            spalten: self.bereiche().iter().map(|b| vec![*b]).collect(),
            ..Anordnung::leer()
        }
    }
}

/// Wohin ein Bereich kommt, vom Nachbarn aus gesehen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seite {
    Links,
    Rechts,
    Unten,
}

/// Ein eigenes Fenster: Größe und, wenn bekannt, Lage auf dem Bildschirm.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Fensterlage {
    pub breite: f32,
    pub hoehe: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ort: Option<(f32, f32)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Anordnung {
    /// Spalten im Hauptfenster von links, darin die Bereiche von oben.
    #[serde(default)]
    pub spalten: Vec<Vec<Bereich>>,
    /// Bereiche mit eigenem Fenster.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fenster: BTreeMap<Bereich, Fensterlage>,
    /// Anteile an der Höhe, wenn mehrere untereinander stehen; ohne Eintrag 1.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub hoehen: BTreeMap<Bereich, f32>,
    /// Breiten, die am Schieber eingestellt sind.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub breiten: BTreeMap<String, f32>,
}

/// Alle drei nebeneinander.
impl Default for Anordnung {
    fn default() -> Self {
        Sicht::Pruefen.standard()
    }
}

impl Anordnung {
    fn leer() -> Anordnung {
        Anordnung {
            spalten: Vec::new(),
            fenster: BTreeMap::new(),
            hoehen: BTreeMap::new(),
            breiten: BTreeMap::new(),
        }
    }

    /// Bringt eine gelesene Anordnung in Ordnung: nichts doppelt, nichts vergessen, mindestens
    /// ein Bereich im Hauptfenster.
    pub fn gueltig(mut self, sicht: Sicht) -> Anordnung {
        let gut = |f: f32| f.is_finite() && f > 0.0;
        let gibt_es = |b: &Bereich| sicht.bereiche().contains(b);
        self.fenster
            .retain(|b, l| gibt_es(b) && gut(l.breite) && gut(l.hoehe));
        for l in self.fenster.values_mut() {
            l.ort = l.ort.filter(|(x, y)| x.is_finite() && y.is_finite());
        }
        self.hoehen.retain(|_, h| gut(*h));
        self.breiten.retain(|_, b| gut(*b));
        let mut da: Vec<Bereich> = self.fenster.keys().copied().collect();
        for s in &mut self.spalten {
            s.retain(|b| {
                let neu = gibt_es(b) && !da.contains(b);
                da.push(*b);
                neu
            });
        }
        self.spalten.retain(|s| !s.is_empty());
        for b in sicht.bereiche() {
            if !self.im_hauptfenster(*b) && !self.fenster.contains_key(b) {
                self.zurueckholen(*b);
            }
        }
        if self.spalten.is_empty() {
            self.zurueckholen(Bereich::Mitte);
        }
        self
    }

    pub fn im_hauptfenster(&self, b: Bereich) -> bool {
        self.spalten.iter().flatten().any(|x| *x == b)
    }

    fn herausnehmen(&mut self, b: Bereich) {
        self.fenster.remove(&b);
        for s in &mut self.spalten {
            s.retain(|x| *x != b);
        }
        self.spalten.retain(|s| !s.is_empty());
    }

    /// Gibt `b` ein eigenes Fenster. Der letzte Bereich bleibt im Hauptfenster (`false`).
    pub fn auskoppeln(&mut self, b: Bereich, lage: Fensterlage) -> bool {
        if self.im_hauptfenster(b) && self.spalten.iter().flatten().count() < 2 {
            return false;
        }
        self.herausnehmen(b);
        self.fenster.insert(b, lage);
        true
    }

    /// Holt `b` ins Hauptfenster, an die übliche Stelle neben die anderen.
    pub fn zurueckholen(&mut self, b: Bereich) {
        self.herausnehmen(b);
        let i = self.spalten.iter().position(|s| s[0] > b);
        self.spalten
            .insert(i.unwrap_or(self.spalten.len()), vec![b]);
    }

    /// Stellt `b` neben oder unter `an`; `false`, wenn das nicht geht.
    pub fn stellen(&mut self, b: Bereich, an: Bereich, seite: Seite) -> bool {
        if b == an || !self.im_hauptfenster(an) {
            return false;
        }
        self.herausnehmen(b);
        let Some(s) = self.spalten.iter().position(|s| s.contains(&an)) else {
            return false;
        };
        match seite {
            Seite::Links => self.spalten.insert(s, vec![b]),
            Seite::Rechts => self.spalten.insert(s + 1, vec![b]),
            Seite::Unten => {
                let i = self.spalten[s].iter().position(|x| *x == an).unwrap_or(0);
                self.spalten[s].insert(i + 1, b);
            }
        }
        true
    }
}

/// Je Sicht eine Anordnung, immer gültig.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(transparent)]
pub struct Anordnungen(BTreeMap<Sicht, Anordnung>);

impl Default for Anordnungen {
    fn default() -> Self {
        use Sicht::{Haus, Karte, KarteBearbeiten, Pruefen, Quellen};
        let alle = [Karte, KarteBearbeiten, Quellen, Pruefen, Haus];
        Anordnungen(alle.into_iter().map(|s| (s, s.standard())).collect())
    }
}

/// Was sich nicht lesen lässt, etwa aus einer neueren Fassung, bleibt beim Standard: Deshalb
/// sollen nicht alle Einstellungen unlesbar sein.
impl<'de> Deserialize<'de> for Anordnungen {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let roh = serde_json::Value::deserialize(d)?;
        let mut aus = Anordnungen::default();
        for (s, a) in &mut aus.0 {
            let name = serde_json::to_value(s).map_err(serde::de::Error::custom)?;
            let gelesen = name.as_str().and_then(|n| roh.get(n)).cloned();
            if let Some(neu) = gelesen.and_then(|v| serde_json::from_value::<Anordnung>(v).ok()) {
                *a = neu.gueltig(*s);
            }
        }
        Ok(aus)
    }
}

impl Anordnungen {
    pub fn ist_standard(&self) -> bool {
        *self == Anordnungen::default()
    }

    pub fn von(&self, s: Sicht) -> &Anordnung {
        &self.0[&s]
    }

    pub fn setzen(&mut self, s: Sicht, a: Anordnung) {
        self.0.insert(s, a);
    }

    pub(super) fn von_mut(&mut self, s: Sicht) -> Option<&mut Anordnung> {
        self.0.get_mut(&s)
    }
}

#[cfg(test)]
mod tests {
    use super::Bereich::{Daneben, Liste, Mitte};
    use super::*;

    const LAGE: Fensterlage = Fensterlage {
        breite: 600.0,
        hoehe: 700.0,
        ort: None,
    };

    #[test]
    fn umstellen_auskoppeln_zurueck() {
        let mut a = Anordnung::default();
        assert!(a.stellen(Daneben, Mitte, Seite::Unten));
        assert_eq!(a.spalten, [vec![Liste], vec![Mitte, Daneben]]);
        assert!(a.stellen(Liste, Daneben, Seite::Rechts));
        assert_eq!(a.spalten, [vec![Mitte, Daneben], vec![Liste]]);
        assert!(!a.stellen(Liste, Liste, Seite::Links));
        assert!(a.auskoppeln(Liste, LAGE));
        assert!(!a.stellen(Mitte, Liste, Seite::Links), "steht draußen");
        assert!(a.auskoppeln(Daneben, LAGE));
        assert!(!a.auskoppeln(Mitte, LAGE), "einer bleibt");
        a.zurueckholen(Daneben);
        a.zurueckholen(Liste);
        assert_eq!(a, Anordnung::default());
    }

    #[test]
    fn unsinniges_wird_geradegezogen() {
        let lesen = |t: &str| serde_json::from_str::<Anordnungen>(t).unwrap();
        assert!(lesen("{}").ist_standard());
        assert!(
            lesen(r#"{"karte": 7, "neues": {}, "haus": {"spalten": [["dach"]]}}"#).ist_standard()
        );
        let a = lesen(r#"{"pruefen": {"spalten": [["mitte", "mitte"], [], ["liste", "mitte"]]}}"#);
        assert_eq!(
            a.von(Sicht::Pruefen).spalten,
            [vec![Mitte], vec![Liste], vec![Daneben]]
        );
        // Bereiche, die es in dieser Sicht nicht gibt, fallen weg; einer bleibt im Hauptfenster.
        let a = lesen(
            r#"{"karte": {"spalten": [["liste"]], "fenster": {
            "mitte": {"breite": 500, "hoehe": 500}, "daneben": {"breite": 500, "hoehe": 500}}}}"#,
        );
        let k = a.von(Sicht::Karte);
        assert_eq!(k.spalten, [vec![Mitte]]);
        assert_eq!(k.fenster.len(), 1);
        let text = serde_json::to_string(&a).unwrap();
        assert_eq!(lesen(&text), a);
    }
}
