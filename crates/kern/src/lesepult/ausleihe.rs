//! Eine Quelle von hier ins Lesepult umziehen und zurücknehmen, was dort geändert wurde.
//!
//! Entwurf: `docs/superpowers/specs/2026-12-27-eigene-arten-einlesen-design.md`, Abschnitt 2.
//! Zurück kommt nur, was an einer mitgegebenen Kennung hängt; angelegt oder gelöscht wird nie
//! etwas. Häuser, Originaltext, Bemerkungen, Notizen, Prüfstand und Zusammenführungen bleiben,
//! wie sie hier sind. Verglichen werden immer drei Stände: ausgegeben (oder zuletzt
//! zurückgenommen), heute hier, und was zurückkommt.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};

use super::abgleich::{
    Fall, Felder, als_text, aus_text, datum_anzeige, datum_lesbar, dazu, ist_tag,
    nennung_feld_schreiben, rolle, vergleichen,
};
use super::datei::{Eintrag, Inhalt, Listenzeile, Nennung, Pruefen, Uebergabe};
use super::projektdatei::{
    DATUM_AM_EINTRAG, dateien, datum_der_nennung, datum_einheitlich, neue_kennung, packen, stellen,
};
use super::projekte::Lage;
use super::zeilen;
use crate::datum::{iso_aus, jahr_aus};
use crate::folge::{AUSTRITT, EINTRITT};
use crate::schreiben::Schreiber;
use crate::{Fehler, Folge, Projekt, Result, anzeige};

/// Damit endet die Kennung jeder Quelle, die von hier kommt. Daran ist sie auch dann zu erkennen,
/// wenn die Projektdatei von dem Umzug nichts (mehr) weiß; eingelesen stünde sonst alles doppelt da.
const ZEICHEN: &str = "1e14e0e0";

/// Was ins Lesepult gegeben wurde.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Umgezogen {
    pub titel: String,
    pub fundstellen: usize,
    pub nennungen: usize,
    pub gebaeude: usize,
}

/// „Gg.“ → „Georg“, so oft. Leer heißt: keine Angabe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aenderung {
    pub feld: &'static str,
    pub alt: String,
    pub neu: String,
    pub anzahl: usize,
    /// Fundstelle, wenn es nur eine ist.
    pub wo: Option<String>,
}

/// Was eine Rückgabe ändert (oder ändern würde).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rueckgabe {
    pub titel: String,
    /// Mit allen Angaben umgezogen; sonst kommen nur Namen und Berufe zurück.
    pub alles: bool,
    /// Häufigste zuerst.
    pub aenderungen: Vec<Aenderung>,
    /// Fundstellen, deren Personen jetzt in anderer Reihenfolge stehen.
    pub umgeordnet: usize,
    /// Bleibt, wie es hier ist, weil es hier inzwischen geändert wurde oder das Lesepult dieselbe
    /// Person verschieden nennt. Je eine Zeile zum Anzeigen.
    pub behalten: Vec<String>,
    /// Angaben, die im Lesepult noch offen sind.
    pub offen: usize,
    /// Personen und Gebäude, die es nur im Lesepult gibt. Sie werden hier nicht angelegt.
    pub neue_personen: usize,
    pub neue_gebaeude: usize,
    /// Personen und Gebäude, die es im Lesepult nicht mehr gibt. Hier bleiben sie.
    pub fehlen_dort: usize,
}

pub(super) fn ist_ausleihe(herkunft: &str) -> bool {
    herkunft.ends_with(ZEICHEN)
}

/// Was heute an einer Nennung steht. `alt`: der Stand für den Vergleich; vom Datum steht hier die
/// lesbare Form.
pub(super) fn nennung_hier(s: &Connection, ereignis: i64, alt: &Felder) -> Result<Felder> {
    let mut f = Felder::new();
    s.query_row(
        "SELECT p.vorname, p.nachname, e.typ, e.beruf, e.zusatz, e.folge, e.jahr, e.datum_text, \
         e.datum FROM events e JOIN persons p ON p.id = e.person_id WHERE e.id = ?1",
        [ereignis],
        |z| {
            for (i, feld) in ["vorname", "nachname", "rolle", "beruf", "zusatz", "folge"]
                .iter()
                .enumerate()
            {
                dazu(&mut f, feld, z.get::<_, Option<String>>(i)?.as_deref());
            }
            let datum = datum_der_nennung(z.get(6)?, z.get(7)?, z.get(8)?);
            datum_dazu(&mut f, datum, alt);
            Ok(())
        },
    )?;
    Ok(f)
}

/// Was heute an einem Gebäude steht.
pub(super) fn gebaeude_hier(s: &Connection, gebaeude: i64, alt: &Felder) -> Result<Felder> {
    let mut f = zeilen::hier(s, gebaeude, alt)?;
    let datum = f.remove("datum");
    datum_dazu(&mut f, datum, alt);
    Ok(f)
}

fn datum_dazu(f: &mut Felder, datum: Option<String>, alt: &Felder) {
    let datum = datum.map(|d| match alt.get("datum") {
        Some(a) if datum_lesbar(a) == d.trim() => a.clone(),
        _ => datum_einheitlich(d.trim().into()),
    });
    dazu(f, "datum", datum.as_deref());
}

/// Was das Lesepult zu einem Feld sagt.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Dort {
    /// Zu prüfen: Darüber ist dort noch nicht entschieden.
    Offen,
    /// Nur erschlossen, oder das Feld gibt es dort (nicht mehr).
    Nichts,
    Wert(Option<String>),
}

/// Auszeichnungen nimmt das Lesepult heraus; das ist keine Änderung.
fn schlicht(t: &str) -> String {
    let t = t
        .replace("[?", "")
        .replace(['_', '⟨', '⟩', '[', ']', '?'], "");
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

struct Lesen<'a> {
    inhalt: &'a Inhalt,
    eintrag: &'a Eintrag,
    /// Umgezogen; sonst kommen nur Namen und Berufe zurück.
    alles: bool,
}

impl Lesen<'_> {
    fn wert(&self, pruefen: &[Pruefen], feld: &str, wert: Option<&str>) -> Dort {
        if pruefen.iter().any(|p| p.feld == feld) {
            return Dort::Offen;
        }
        let wert = wert.map(str::trim).filter(|w| !w.is_empty());
        if wert.is_none() && !self.alles {
            return Dort::Nichts;
        }
        Dort::Wert(wert.map(str::to_string))
    }

    /// Eine eigene Angabe mit dieser Bedeutung; ohne ein solches Feld ist auch nichts gelöscht.
    fn eigen(
        &self,
        wo: &str,
        bedeutet: &str,
        werte: &[super::datei::Wert],
        pruefen: &[Pruefen],
    ) -> Dort {
        let Some(feld) = zeilen::mit_bedeutung(self.inhalt, &self.eintrag.art, wo, bedeutet).next()
        else {
            return Dort::Nichts;
        };
        let w = werte.iter().find(|w| w.feld == feld.feld);
        let wert = w.and_then(|w| w.datum.as_deref().or_else(|| zeilen::text(w)));
        self.wert(pruefen, &feld.feld, wert)
    }

    /// Das eigene Datum; steht es am Eintrag, gilt dessen Datum, solange kein eigenes dasteht.
    fn datum(
        &self,
        wo: &str,
        werte: &[super::datei::Wert],
        pruefen: &[Pruefen],
        alt: &Felder,
    ) -> Dort {
        let eigenes = self.eigen(wo, "datum", werte, pruefen);
        if !alt.contains_key(DATUM_AM_EINTRAG)
            || matches!(eigenes, Dort::Offen | Dort::Wert(Some(_)))
        {
            return eigenes;
        }
        let e = self.eintrag;
        self.wert(&e.pruefen, "datum", e.datum.as_deref())
    }

    fn nennung(&self, n: &Nennung, alt: &Felder) -> Vec<(&'static str, Dort)> {
        let fest = |dort: &str, wert: &Option<String>| {
            if n.erschlossen.iter().any(|e| e == dort) {
                return Dort::Nichts;
            }
            self.wert(&n.pruefen, dort, wert.as_deref())
        };
        let mut aus = vec![
            ("vorname", fest("vorname", &n.vorname)),
            ("nachname", fest("name", &n.name)),
            ("beruf", fest("beruf", &n.beruf)),
        ];
        if self.alles {
            // Ein- und Austritt sind mitgegeben und bedeuten deshalb auch dort dasselbe
            let von_hier = alt.get("rolle").is_some_and(|a| *a == n.rolle)
                || [EINTRITT, AUSTRITT].contains(&n.rolle.as_str());
            let r = if von_hier {
                n.rolle.clone()
            } else {
                rolle(&self.eintrag.art, n)
            };
            let folge = n.folge.as_deref().and_then(|f| match f {
                "gemeinsam" => Some(Folge::Gemeinsam),
                "danach" => Some(Folge::Nachfolger),
                _ => None,
            });
            aus.extend([
                ("rolle", Dort::Wert(Some(r))),
                ("datum", self.datum("person", &n.werte, &n.pruefen, alt)),
                ("zusatz", fest("stand", &n.stand)),
                ("folge", Dort::Wert(folge.map(|f| f.als_text().into()))),
            ]);
        }
        aus
    }

    fn gebaeude(&self, z: &Listenzeile, alt: &Felder) -> Vec<(&'static str, Dort)> {
        vec![
            (
                "gebaeude",
                self.eigen(&z.liste, "gebaeude", &z.werte, &z.pruefen),
            ),
            ("wert", self.eigen(&z.liste, "wert", &z.werte, &z.pruefen)),
            ("datum", self.datum(&z.liste, &z.werte, &z.pruefen, alt)),
        ]
    }
}

/// Name eines Felds, wie er gespeichert und verglichen wird; zum Anzeigen [`feld_anzeige`].
fn feld_name(feld: &str) -> &'static str {
    match feld {
        "vorname" => "Vorname",
        "nachname" => "Familienname",
        "beruf" => "Beruf",
        "rolle" => "Rolle",
        "zusatz" => "Zusatz",
        "folge" => "Zur Person davor",
        "gebaeude" => "Gebäude",
        "wert" => "Wert",
        _ => "Datum",
    }
}

fn feld_anzeige(feld: &'static str) -> &'static str {
    match feld {
        "Vorname" => tr!("Vorname", "First name"),
        "Familienname" => tr!("Familienname", "Family name"),
        "Beruf" => tr!("Beruf", "Occupation"),
        "Rolle" => tr!("Rolle", "Role"),
        "Zusatz" => tr!("Zusatz", "Addition"),
        "Zur Person davor" => tr!("Zur Person davor", "To previous person"),
        "Gebäude" => tr!("Gebäude", "Building"),
        "Wert" => tr!("Wert", "Value"),
        "Datum" => tr!("Datum", "Date"),
        _ => feld,
    }
}

fn wert_anzeige(feld: &str, wert: &str) -> String {
    match (feld, wert) {
        ("Zur Person davor", "gemeinsam") => tr!("gemeinsam", "jointly").into(),
        ("Zur Person davor", "nachfolger") => tr!("danach", "afterwards").into(),
        ("Zur Person davor", _) => tr!("eigenständig", "separate").into(),
        (_, "") => tr!("(leer)", "(empty)").into(),
        ("Rolle", w) => anzeige::rolle(w).into(),
        ("Datum", w) => datum_anzeige(w),
        (_, w) => w.into(),
    }
}

impl Aenderung {
    /// Name des Felds in der Sprache der Oberfläche.
    pub fn feld_anzeige(&self) -> &'static str {
        feld_anzeige(self.feld)
    }

    pub fn alt_anzeige(&self) -> String {
        wert_anzeige(self.feld, &self.alt)
    }

    pub fn neu_anzeige(&self) -> String {
        wert_anzeige(self.feld, &self.neu)
    }

    /// Namen gehören der Person, alles andere der Nennung oder dem Gebäude.
    pub fn an_der_person(&self) -> bool {
        ["Vorname", "Familienname"].contains(&self.feld)
    }
}

fn ganz(f: &Felder) -> String {
    let teil = |t: &str| f.get(t).map_or("", String::as_str);
    format!("{} {}", teil("vorname"), teil("nachname"))
        .trim()
        .to_string()
}

/// Ein ausgegebener Teil: eine Nennung oder ein Gebäude.
struct Bekannt {
    /// Ereignis oder Gebäude; `None`, wenn es hier inzwischen gelöscht ist. Das bleibt so.
    id: Option<i64>,
    /// Kennung der Fundstelle (nur Nennungen).
    eintrag: String,
    platz: i64,
    stand: Felder,
}

fn bekannte(s: &Schreiber, sql: &str, herkunft: &str) -> Result<HashMap<String, Bekannt>> {
    Ok(s.tx
        .prepare(sql)?
        .query_map([herkunft], |r| {
            Ok((
                r.get(0)?,
                Bekannt {
                    id: r.get(1)?,
                    stand: aus_text(&r.get::<_, String>(2)?),
                    eintrag: r.get(3)?,
                    platz: r.get(4)?,
                },
            ))
        })?
        .collect::<rusqlite::Result<_>>()?)
}

/// Ein neuer Name für eine Person, von einer ihrer Nennungen.
struct NeuerName {
    neu: Option<String>,
    /// Hier steht noch, was ausgegeben wurde.
    unberuehrt: bool,
    wo: String,
}

/// Schreibt ein Feld: Name, bisher ausgegebener und neuer Wert.
type Schreiben<'a> = dyn Fn(&'static str, Option<&String>, Option<&String>) -> Result<()> + 'a;

struct Lauf<'a, 't> {
    s: &'a Schreiber<'t>,
    aus: Rueckgabe,
    /// (Feld, alt, neu) → wie oft und wo.
    zahl: BTreeMap<(&'static str, String, String), (usize, String)>,
    /// Person → ihr heutiger Name und was zurückkommt, je Feld.
    namen: BTreeMap<i64, (Felder, BTreeMap<&'static str, Vec<NeuerName>>)>,
}

impl Lauf<'_, '_> {
    fn geaendert(&mut self, feld: &str, alt: Option<&String>, neu: Option<&String>, wo: &str) {
        let text = |t: Option<&String>| t.cloned().unwrap_or_default();
        let z = self
            .zahl
            .entry((feld_name(feld), text(alt), text(neu)))
            .or_insert_with(|| (0, wo.into()));
        z.0 += 1;
    }

    fn behalten(&mut self, feld: &str, wer: &str, hier: Option<&String>, neu: Option<&String>) {
        let feld = feld_name(feld);
        let zeigen = |t: Option<&String>| wert_anzeige(feld, t.map_or("", String::as_str));
        self.aus.behalten.push(trf!(
            "{} von {wer}: hier „{}“, im Lesepult „{}“",
            "{} of {wer}: here “{}”, in Lesepult “{}”",
            feld_anzeige(feld),
            zeigen(hier),
            zeigen(neu)
        ));
    }

    /// Vergleicht die Felder einer Nennung oder eines Gebäudes und liefert den Stand danach.
    /// Namen sammelt `namen`, alles andere schreibt `schreiben` sofort.
    fn felder(
        &mut self,
        b: &Bekannt,
        dort: Vec<(&'static str, Dort)>,
        hier: &Felder,
        (wer, wo): (&str, &str),
        schreiben: &Schreiben,
    ) -> Result<(Felder, Vec<(&'static str, NeuerName)>)> {
        let mut stand = b.stand.clone();
        let mut namen = Vec::new();
        for (feld, d) in dort {
            let neu = match d {
                Dort::Offen => {
                    self.aus.offen += 1;
                    continue;
                }
                Dort::Nichts => continue,
                Dort::Wert(w) => w,
            };
            let alt = b.stand.get(feld);
            if neu.as_ref() == alt || neu.as_deref().map(schlicht) == alt.map(|a| schlicht(a)) {
                continue;
            }
            let h = hier.get(feld);
            if ["vorname", "nachname"].contains(&feld) {
                namen.push((
                    feld,
                    NeuerName {
                        unberuehrt: alt == h,
                        neu: neu.clone(),
                        wo: wo.into(),
                    },
                ));
            } else {
                match vergleichen(alt, h, neu.as_ref()) {
                    Fall::Bleibt => {}
                    Fall::Uebernehmen => {
                        schreiben(feld, alt, neu.as_ref())?;
                        self.geaendert(feld, h, neu.as_ref(), wo);
                    }
                    Fall::Fragen => self.behalten(feld, wer, h, neu.as_ref()),
                }
            }
            // auch was hier bleibt: einmal genannt genügt
            match neu {
                Some(w) => stand.insert(feld.into(), w),
                None => stand.remove(feld),
            };
        }
        Ok((stand, namen))
    }

    fn nennung(&mut self, l: &Lesen, n: &Nennung, b: &Bekannt, id: i64, wo: &str) -> Result<()> {
        let s = self.s;
        let hier = nennung_hier(&s.tx, id, &b.stand)?;
        let person: i64 =
            s.tx.query_row("SELECT person_id FROM events WHERE id = ?1", [id], |r| {
                r.get(0)
            })?;
        let schreiben =
            |feld: &'static str, alt: Option<&String>, neu: Option<&String>| -> Result<()> {
                match feld {
                    "datum" => {
                        let (text, iso, jahr) = datum_teile(neu);
                        s.tx.execute(
                        "UPDATE events SET jahr = ?1, datum = ?2, datum_text = ?3 WHERE id = ?4",
                        params![jahr, iso, text, id],
                    )?;
                    }
                    _ => nennung_feld_schreiben(s, id, feld, neu.map(String::as_str))?,
                }
                if ["beruf", "zusatz"].contains(&feld) {
                    // die Angabe an der Person, wenn sie von dieser Nennung stammt
                    s.tx.execute(
                        &format!("UPDATE persons SET {feld} = ?1 WHERE id = ?2 AND {feld} = ?3"),
                        params![neu, person, alt],
                    )?;
                }
                Ok(())
            };
        let wer = ganz(&hier);
        let (stand, namen) =
            self.felder(b, l.nennung(n, &b.stand), &hier, (&wer, wo), &schreiben)?;
        if !namen.is_empty() {
            let p = self
                .namen
                .entry(person)
                .or_insert_with(|| (hier, BTreeMap::new()));
            for (feld, neu) in namen {
                p.1.entry(feld).or_default().push(neu);
            }
        }
        s.tx.execute(
            "UPDATE ausleihe_nennungen SET stand = ?1 WHERE kennung = ?2",
            params![als_text(&stand), n.kennung],
        )?;
        Ok(())
    }

    fn gebaeude(
        &mut self,
        l: &Lesen,
        z: &Listenzeile,
        b: &Bekannt,
        id: i64,
        wo: &str,
    ) -> Result<()> {
        let s = self.s;
        let hier = gebaeude_hier(&s.tx, id, &b.stand)?;
        let schreiben =
            |feld: &'static str, _: Option<&String>, neu: Option<&String>| -> Result<()> {
                if feld == "datum" {
                    let (text, iso, _) = datum_teile(neu);
                    s.tx.execute(
                        "UPDATE buildings SET datum_text = ?1, datum = ?2 WHERE id = ?3",
                        params![text, iso, id],
                    )?;
                    return Ok(());
                }
                zeilen::feld_schreiben(s, id, feld, neu.map(String::as_str))
            };
        let wer = match hier.get("gebaeude") {
            Some(g) => format!("{g} ({wo})"),
            None => wo.to_string(),
        };
        let (stand, _) = self.felder(b, l.gebaeude(z, &b.stand), &hier, (&wer, wo), &schreiben)?;
        s.tx.execute(
            "UPDATE ausleihe_gebaeude SET stand = ?1 WHERE kennung = ?2",
            params![als_text(&stand), z.kennung],
        )?;
        Ok(())
    }

    /// Namen gehören der Person: Alle ihre Nennungen müssen dasselbe sagen.
    fn namen_schreiben(&mut self) -> Result<()> {
        for (person, (hier, felder)) in std::mem::take(&mut self.namen) {
            let wer = ganz(&hier);
            let mut ziel = hier.clone();
            let mut neue = Vec::new();
            for (feld, werte) in felder {
                let neu = &werte[0].neu;
                let h = hier.get(feld);
                if werte.iter().any(|w| w.neu != *neu) {
                    let mut alle: Vec<&str> = werte
                        .iter()
                        .map(|w| w.neu.as_deref().unwrap_or(tr!("(leer)", "(empty)")))
                        .collect();
                    alle.sort_unstable();
                    alle.dedup();
                    self.aus.behalten.push(trf!(
                        "{} von {wer}: im Lesepult verschieden ({})",
                        "{} of {wer}: differs in Lesepult ({})",
                        feld_anzeige(feld_name(feld)),
                        alle.join(", ")
                    ));
                } else if h != neu.as_ref() && werte.iter().any(|w| w.unberuehrt) {
                    match neu {
                        Some(n) => ziel.insert(feld.into(), n.clone()),
                        None => ziel.remove(feld),
                    };
                    neue.push((feld, neu.clone(), werte[0].wo.clone()));
                } else if h != neu.as_ref() {
                    self.behalten(feld, &wer, h, neu.as_ref());
                }
            }
            if neue.is_empty() {
                continue;
            }
            if ganz(&ziel).is_empty() {
                // eine Person ganz ohne Namen wäre hier nicht mehr zu finden
                for (feld, neu, _) in neue {
                    self.behalten(feld, &wer, hier.get(feld), neu.as_ref());
                }
                continue;
            }
            // was in der Quelle steht, bleibt an jeder Nennung
            self.s.tx.execute(
                "UPDATE events SET name_original = (SELECT trim(vorname || ' ' || nachname) \
                 FROM persons WHERE id = person_id) WHERE name_original IS NULL AND person_id = ?1",
                [person],
            )?;
            for (feld, neu, wo) in neue {
                self.s.tx.execute(
                    &format!("UPDATE persons SET {feld} = ?1 WHERE id = ?2"),
                    params![neu.as_deref().unwrap_or_default(), person],
                )?;
                self.geaendert(feld, hier.get(feld), neu.as_ref(), &wo);
            }
        }
        Ok(())
    }

    /// Haben die Personen eines Eintrags im Lesepult eine andere Reihenfolge, gilt sie auch hier,
    /// solange hier niemand umgeordnet hat.
    fn umordnen(&mut self, e: &Eintrag, bekannt: &HashMap<String, Bekannt>) -> Result<()> {
        let da: Vec<(&str, i64, &Bekannt)> = e
            .personen
            .iter()
            .filter_map(|n| {
                let b = bekannt.get(&n.kennung).filter(|b| b.eintrag == e.kennung)?;
                Some((n.kennung.as_str(), b.id?, b))
            })
            .collect();
        if da.is_sorted_by_key(|x| x.2.platz) {
            return Ok(());
        }
        let mut bisher = da.clone();
        bisher.sort_by_key(|x| x.2.platz);
        let reihe = |id: i64| -> Result<Option<i64>> {
            Ok(self
                .s
                .tx
                .query_row("SELECT reihenfolge FROM events WHERE id = ?1", [id], |r| {
                    r.get(0)
                })?)
        };
        let mut plaetze: Vec<(Option<i64>, i64)> = bisher
            .iter()
            .map(|x| Ok((reihe(x.1)?, x.1)))
            .collect::<Result<_>>()?;
        if plaetze.is_sorted() {
            // dieselben Plätze neu verteilen, damit hier Ergänzte stehen bleiben
            let frei = plaetze.iter().all(|p| p.0.is_some())
                && plaetze.windows(2).all(|p| p[0].0 != p[1].0);
            if !frei {
                for (i, p) in plaetze.iter_mut().enumerate() {
                    p.0 = Some(i as i64 + 1);
                }
            }
            for (p, x) in plaetze.iter().zip(&da) {
                self.s.tx.execute(
                    "UPDATE events SET reihenfolge = ?1 WHERE id = ?2",
                    params![p.0, x.1],
                )?;
            }
            self.aus.umgeordnet += 1;
        }
        for (i, x) in da.iter().enumerate() {
            self.s.tx.execute(
                "UPDATE ausleihe_nennungen SET platz = ?1 WHERE kennung = ?2",
                params![i as i64, x.0],
            )?;
        }
        Ok(())
    }
}

/// Text, ISO-Datum und Jahr, wie sie hier gespeichert werden.
fn datum_teile(neu: Option<&String>) -> (Option<String>, Option<String>, Option<i32>) {
    let Some(d) = neu else {
        return (None, None, None);
    };
    let iso = if ist_tag(d) {
        Some(d.clone())
    } else {
        iso_aus(d, None)
    };
    let jahr = jahr_aus(d, iso.as_deref());
    (Some(datum_lesbar(d)), iso, jahr)
}

/// „Nr. 102, fortl. Nr. 50“: die Fundstelle zu einem Ereignis oder Gebäude.
fn wo(s: &Schreiber, sql: &str, id: i64) -> Result<String> {
    Ok(s.tx
        .query_row(sql, [id], |r| r.get(0))
        .optional()?
        .unwrap_or_default())
}

fn zuruecknehmen_in(s: &Schreiber, u: &Uebergabe) -> Result<Rueckgabe> {
    let herkunft = u.herkunft();
    let da: Option<(String, bool)> =
        s.tx.query_row(
            "SELECT titel, alles FROM ausleihen WHERE herkunft = ?1",
            [herkunft],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((titel, alles)) = da else {
        return Err(Fehler::Ungueltig(
            tr!(
                "Von diesem Umzug weiß diese Projektdatei nichts.",
                "This project file knows nothing about this move."
            )
            .into(),
        ));
    };
    let nennungen = bekannte(
        s,
        "SELECT kennung, event_id, stand, eintrag, platz FROM ausleihe_nennungen \
         WHERE herkunft = ?1",
        herkunft,
    )?;
    let gebaeude = bekannte(
        s,
        "SELECT kennung, building_id, stand, '', 0 FROM ausleihe_gebaeude WHERE herkunft = ?1",
        herkunft,
    )?;
    let i = &u.inhalt;
    let mut lauf = Lauf {
        s,
        aus: Rueckgabe {
            titel,
            alles,
            ..Default::default()
        },
        zahl: BTreeMap::new(),
        namen: BTreeMap::new(),
    };
    let mut gesehen: HashSet<&str> = HashSet::new();
    for e in &i.eintraege {
        let l = Lesen {
            inhalt: i,
            eintrag: e,
            alles,
        };
        gesehen.extend(e.ungeklaert.iter().map(String::as_str));
        for n in &e.personen {
            gesehen.insert(&n.kennung);
            match nennungen.get(&n.kennung) {
                None => lauf.aus.neue_personen += 1,
                Some(b) => {
                    if let Some(id) = b.id {
                        let wo = wo(
                            s,
                            "SELECT c.angabe FROM citations c JOIN event_citations ec \
                             ON ec.citation_id = c.id WHERE ec.event_id = ?1",
                            id,
                        )?;
                        lauf.nennung(&l, n, b, id, &wo)?;
                    }
                }
            }
        }
        if !alles {
            continue;
        }
        lauf.umordnen(e, &nennungen)?;
        for z in &e.listen {
            gesehen.insert(&z.kennung);
            match gebaeude.get(&z.kennung) {
                None => {
                    let wo = zeilen::mit_bedeutung(i, &e.art, &z.liste, "gebaeude").next();
                    lauf.aus.neue_gebaeude += usize::from(wo.is_some());
                }
                Some(b) => {
                    if let Some(id) = b.id {
                        let wo = wo(
                            s,
                            "SELECT c.angabe FROM citations c JOIN buildings b \
                             ON b.citation_id = c.id WHERE b.id = ?1",
                            id,
                        )?;
                        lauf.gebaeude(&l, z, b, id, &wo)?;
                    }
                }
            }
        }
    }
    lauf.namen_schreiben()?;
    // Nur wenn die Datei alles enthält, ist etwas Fehlendes auch gelöscht.
    if i.umfang.is_none() && i.nicht_gelesen.is_empty() {
        lauf.aus.fehlen_dort = (nennungen.iter().chain(&gebaeude))
            .filter(|(k, b)| b.id.is_some() && !gesehen.contains(k.as_str()))
            .count();
    }
    let mut aus = lauf.aus;
    aus.aenderungen = lauf
        .zahl
        .into_iter()
        .map(|((feld, alt, neu), (anzahl, wo))| Aenderung {
            feld,
            alt,
            neu,
            anzahl,
            wo: (anzahl == 1 && !wo.is_empty()).then_some(wo),
        })
        .collect();
    aus.aenderungen.sort_by_key(|a| std::cmp::Reverse(a.anzahl));
    s.tx.execute(
        "UPDATE ausleihen SET pruefsumme = ?1 WHERE herkunft = ?2",
        params![u.pruefsumme, herkunft],
    )?;
    Ok(aus)
}

impl Projekt {
    /// Schreibt eine Quelle mit allen Angaben als Projektdatei für das Lesepult (`.lesepult`),
    /// ohne Fotos, und merkt sich, welche Kennung wozu gehört. Jeder Umzug steht für sich: Auch
    /// was aus einer früheren Datei zurückkommt, findet noch seinen Platz.
    pub fn quelle_umziehen(&mut self, quelle: i64, ziel: &Path) -> Result<Umgezogen> {
        self.transaktion(|s| {
            let (titel, typ): (String, Option<String>) =
                s.tx.query_row(
                    "SELECT titel, typ FROM sources WHERE id = ?1",
                    [quelle],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?
                .ok_or_else(|| {
                    Fehler::Ungueltig(
                        tr!(
                            "Diese Quelle gibt es nicht mehr.",
                            "This source no longer exists."
                        )
                        .into(),
                    )
                })?;
            let stellen = stellen(s, quelle)?;
            if stellen.is_empty() {
                return Err(Fehler::Ungueltig(trf!(
                    "In „{titel}“ steht nichts, was umziehen könnte: keine Fundstelle von hier.",
                    "“{titel}” holds nothing that could move: no source entry from here."
                )));
            }
            let herkunft = format!("{}{ZEICHEN}", &neue_kennung(s)?[..24]);
            s.tx.execute(
                "INSERT INTO ausleihen (herkunft, source_id, titel, ausgegeben, alles) \
                 VALUES (?1, ?2, ?3, strftime('%Y-%m-%dT%H:%M', 'now', 'localtime'), 1)",
                params![herkunft, quelle, titel],
            )?;
            let mut nennung = s.tx.prepare(
                "INSERT INTO ausleihe_nennungen (kennung, herkunft, event_id, stand, eintrag, platz) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            let mut gebaeude = s.tx.prepare(
                "INSERT INTO ausleihe_gebaeude (kennung, herkunft, building_id, stand) \
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for st in &stellen {
                for (platz, p) in st.personen.iter().enumerate() {
                    nennung.execute(params![
                        p.kennung,
                        herkunft,
                        p.id,
                        als_text(&p.felder),
                        st.kennung,
                        platz as i64
                    ])?;
                }
                for g in &st.gebaeude {
                    gebaeude.execute(params![g.kennung, herkunft, g.id, als_text(&g.felder)])?;
                }
            }
            packen(ziel, &dateien(&herkunft, &titel, typ.as_deref(), &stellen)).map_err(|e| {
                Fehler::Ungueltig(trf!(
                    "{} lässt sich nicht schreiben: {e}",
                    "{} cannot be written: {e}",
                    ziel.display()
                ))
            })?;
            Ok(Umgezogen {
                titel,
                fundstellen: stellen.len(),
                nennungen: stellen.iter().map(|x| x.personen.len()).sum(),
                gebaeude: stellen.iter().map(|x| x.gebaeude.len()).sum(),
            })
        })
    }

    pub(super) fn ausleihe_lage(&self, u: &Uebergabe) -> Result<Lage> {
        let da: Option<Option<String>> = self
            .conn
            .query_row(
                "SELECT pruefsumme FROM ausleihen WHERE herkunft = ?1",
                [u.herkunft()],
                |r| r.get(0),
            )
            .optional()?;
        Ok(match da {
            None => Lage::FremdeAusleihe,
            Some(Some(summe)) if summe == u.pruefsumme => Lage::Unveraendert,
            Some(_) => Lage::Rueckgabe,
        })
    }

    /// Was die Rückgabe ändern würde; geschrieben wird nichts.
    pub fn ausleihe_vorschau(&mut self, u: &Uebergabe) -> Result<Rueckgabe> {
        let s = Schreiber {
            tx: self.conn.transaction()?,
        };
        // ohne `commit` nimmt SQLite alles zurück
        zuruecknehmen_in(&s, u)
    }

    /// Übernimmt in einem Schritt, was im Lesepult geändert wurde.
    pub fn ausleihe_zuruecknehmen(&mut self, u: &Uebergabe) -> Result<Rueckgabe> {
        self.transaktion(|s| zuruecknehmen_in(s, u))
    }
}
