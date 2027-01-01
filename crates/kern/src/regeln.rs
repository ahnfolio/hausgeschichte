//! Zuordnungsregeln: was Verbindungswörter („nun“, „und“) und Zeilenmuster („abg. 1805“,
//! „derselbe“) in einer Quelle bedeuten. Die Regeln stehen je Projekt in der Projektdatei
//! (Vorgaben aus Schema 5) und wirken im Import, beim Erledigen von „Zeile nicht zugeordnet“
//! und in der Besitzerfolge (gemeinsame Besitzer als eine Stufe, Nachfolger als nächste).

use std::sync::LazyLock;

use regex::Regex;
use rusqlite::{OptionalExtension, Transaction, params};

use crate::{Fehler, Projekt, Result};

/// Wie eine Nennung zur vorigen Nennung ihrer Fundstelle steht.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Folge {
    /// Gleichzeitig Besitzer („und“): dieselbe Stufe der Besitzerfolge.
    Gemeinsam,
    /// Ausdrücklich der nächste Besitzer („nun“, neue Zeile nach einer Gebäudezeile), ohne Jahr.
    Nachfolger,
}

impl Folge {
    pub fn als_text(self) -> &'static str {
        match self {
            Folge::Gemeinsam => "gemeinsam",
            Folge::Nachfolger => "nachfolger",
        }
    }

    pub fn aus_text(t: &str) -> Option<Folge> {
        match t {
            "gemeinsam" => Some(Folge::Gemeinsam),
            "nachfolger" => Some(Folge::Nachfolger),
            _ => None,
        }
    }
}

/// Was eine Zeile bewirkt, auf die eine Regel passt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Bedeutung {
    /// Die folgenden Personen folgen den vorigen als Besitzer, ohne Jahr („nun“).
    Nachfolger,
    /// Die folgende Person besitzt gemeinsam mit der vorigen („und“).
    Gemeinsam,
    /// Zeilenmuster: Ein Name in einer neuen Zeile nach einer Gebäudezeile ist ein Nachfolger.
    NachfolgerNachGebaeude,
    /// Kein neuer Besitzer, dieselbe Person wie zuvor („derselbe“); Zeile als Vermerk.
    Dieselbe,
    /// Die Erben der vorigen Person („Erben“): Zusatz an der vorigen Nennung.
    Erben,
    /// Abgang eines Gebäudes mit Jahr („abg. 1805“): als Bemerkung „abgegangen 1805“.
    Abgang,
    /// Verweis oder Vermerk („siehe 301“): die Zeile als Bemerkung übernehmen.
    Bemerkung,
}

impl Bedeutung {
    pub const ALLE: [Bedeutung; 7] = [
        Bedeutung::Nachfolger,
        Bedeutung::Gemeinsam,
        Bedeutung::NachfolgerNachGebaeude,
        Bedeutung::Dieselbe,
        Bedeutung::Erben,
        Bedeutung::Abgang,
        Bedeutung::Bemerkung,
    ];

    pub fn als_text(self) -> &'static str {
        match self {
            Bedeutung::Nachfolger => "nachfolger",
            Bedeutung::Gemeinsam => "gemeinsam",
            Bedeutung::NachfolgerNachGebaeude => "nachfolger_nach_gebaeude",
            Bedeutung::Dieselbe => "dieselbe",
            Bedeutung::Erben => "erben",
            Bedeutung::Abgang => "abgang",
            Bedeutung::Bemerkung => "bemerkung",
        }
    }

    pub fn aus_text(t: &str) -> Option<Bedeutung> {
        Bedeutung::ALLE.into_iter().find(|b| b.als_text() == t)
    }

    /// Für Menschen, etwa in der Regelliste: „Nachfolger (ohne Jahr)“.
    pub fn name(self) -> &'static str {
        match self {
            Bedeutung::Nachfolger => tr!("Nachfolger (ohne Jahr)", "Successor (no year)"),
            Bedeutung::Gemeinsam => tr!("gemeinsame Besitzer", "joint owners"),
            Bedeutung::NachfolgerNachGebaeude => tr!(
                "Name nach Gebäudezeile = Nachfolger",
                "Name after building line = successor"
            ),
            Bedeutung::Dieselbe => tr!("dieselbe Person wie zuvor", "same person as before"),
            Bedeutung::Erben => tr!("Erben der vorigen Person", "heirs of the previous person"),
            Bedeutung::Abgang => tr!(
                "Abgang mit Jahr (Bemerkung)",
                "Departure with year (remark)"
            ),
            Bedeutung::Bemerkung => tr!("als Bemerkung übernehmen", "take over as remark"),
        }
    }

    /// Ein Verbindungswort, das auch am Anfang oder Ende einer Namenszeile stehen kann.
    pub fn ist_verbindung(self) -> bool {
        matches!(self, Bedeutung::Nachfolger | Bedeutung::Gemeinsam)
    }

    /// Die Folge, die die Regel der nächsten Nennung gibt.
    pub fn folge(self) -> Option<Folge> {
        match self {
            Bedeutung::Nachfolger | Bedeutung::NachfolgerNachGebaeude => Some(Folge::Nachfolger),
            Bedeutung::Gemeinsam => Some(Folge::Gemeinsam),
            _ => None,
        }
    }
}

/// Eine Regel: Muster → Bedeutung.
#[derive(Debug, Clone, PartialEq)]
pub struct Zuordnungsregel {
    /// `0` für eine Regel, die nicht aus der Projektdatei stammt (Vorgaben).
    pub id: i64,
    pub muster: String,
    pub bedeutung: Bedeutung,
}

/// Die Regeln eines Projekts in ihrer Reihenfolge.
#[derive(Debug, Clone, PartialEq)]
pub struct Zuordnungsregeln(pub Vec<Zuordnungsregel>);

/// Eine Zeile, auf die eine Regel passt.
#[derive(Debug, Clone, PartialEq)]
pub struct Treffer<'a> {
    pub regel: &'a Zuordnungsregel,
    /// Die Jahreszahl für „JJJJ“ im Muster.
    pub jahr: Option<i32>,
}

/// Die Vorgaben, wie sie Schema 5 in jede Projektdatei schreibt.
const VORGABEN: [(&str, Bedeutung); 15] = [
    ("nun", Bedeutung::Nachfolger),
    ("nunc", Bedeutung::Nachfolger),
    ("nc.", Bedeutung::Nachfolger),
    ("und", Bedeutung::Gemeinsam),
    ("u.", Bedeutung::Gemeinsam),
    ("gemeinschaftlich mit", Bedeutung::Gemeinsam),
    ("Name nach Gebäudezeile", Bedeutung::NachfolgerNachGebaeude),
    ("derselbe", Bedeutung::Dieselbe),
    ("dieselbe", Bedeutung::Dieselbe),
    ("Erben", Bedeutung::Erben),
    ("Consorten", Bedeutung::Erben),
    ("abg. JJJJ", Bedeutung::Abgang),
    ("JJJJ abg.", Bedeutung::Abgang),
    ("siehe …", Bedeutung::Bemerkung),
    ("vid. …", Bedeutung::Bemerkung),
];

/// Kleinbuchstaben, Leerraum zusammengefasst.
fn normal(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Das Muster als regulärer Ausdruck über den normalisierten Text.
fn ausdruck(muster: &str) -> Option<Regex> {
    let m = normal(muster);
    if m.is_empty() {
        return None;
    }
    let mut r = String::from("^");
    let mut rest = m.as_str();
    while !rest.is_empty() {
        if let Some(n) = rest.strip_prefix("jjjj") {
            r.push_str(r"(\d{4})");
            rest = n;
        } else if let Some(n) = rest.strip_prefix('…') {
            r.push_str(".+");
            rest = n;
        } else if let Some(n) = rest.strip_prefix("...") {
            r.push_str(".+");
            rest = n;
        } else {
            let c = rest.chars().next().unwrap_or(' ');
            r.push_str(&regex::escape(&c.to_string()));
            rest = &rest[c.len_utf8()..];
        }
    }
    // „nunc“ trifft auch „nunc.“
    if m.ends_with(char::is_alphabetic) {
        r.push_str(r"\.?");
    }
    r.push('$');
    Regex::new(&r).ok()
}

static AUFZAEHLUNG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-g]\.\s+").unwrap());

impl Zuordnungsregeln {
    /// Die Vorgaben (wie in einer neuen Projektdatei).
    pub fn vorgaben() -> Zuordnungsregeln {
        Zuordnungsregeln(
            VORGABEN
                .iter()
                .map(|(m, b)| Zuordnungsregel {
                    id: 0,
                    muster: (*m).to_string(),
                    bedeutung: *b,
                })
                .collect(),
        )
    }

    /// Die erste Regel, deren Muster die ganze Zeile trifft (ohne das Zeilenmuster
    /// „Name nach Gebäudezeile“, das auf keinen Text passt).
    pub fn zeile(&self, text: &str) -> Option<Treffer<'_>> {
        let t = normal(text);
        if t.is_empty() {
            return None;
        }
        self.0
            .iter()
            .filter(|r| r.bedeutung != Bedeutung::NachfolgerNachGebaeude)
            .find_map(|r| {
                let c = ausdruck(&r.muster)?.captures(&t)?;
                Some(Treffer {
                    regel: r,
                    jahr: c.get(1).and_then(|j| j.as_str().parse().ok()),
                })
            })
    }

    /// Ein Verbindungswort am Anfang einer Namenszeile („nun Adam Reusner“): Bedeutung und
    /// der Rest der Zeile.
    pub fn vorn<'t>(&self, text: &'t str) -> Option<(Bedeutung, &'t str)> {
        let t = text.trim_start();
        self.verbindungen().find_map(|(wort, b)| {
            let n = wort.chars().count();
            let kopf: String = t.chars().take(n).collect();
            let mut rest = &t[kopf.len()..];
            // „nunc. Niklaus Bauer“
            if !wort.ends_with('.') {
                rest = rest.strip_prefix('.').unwrap_or(rest);
            }
            (kopf.to_lowercase() == wort && rest.starts_with(char::is_whitespace))
                .then(|| (b, rest.trim()))
                .filter(|(_, r)| !r.is_empty())
        })
    }

    /// Ein Verbindungswort am Ende einer Namenszeile („Joseph Hepp und“).
    pub fn hinten<'t>(&self, text: &'t str) -> Option<(Bedeutung, &'t str)> {
        let t = text.trim_end();
        self.verbindungen().find_map(|(wort, b)| {
            let n = wort.chars().count();
            let laenge = t.chars().count();
            if laenge <= n {
                return None;
            }
            let schnitt = t.char_indices().nth(laenge - n).map(|(i, _)| i)?;
            let (rest, ende) = t.split_at(schnitt);
            (ende.to_lowercase() == wort && rest.ends_with(char::is_whitespace))
                .then(|| (b, rest.trim()))
                .filter(|(_, r)| !r.is_empty())
        })
    }

    /// Verbindungswörter (Muster ohne Platzhalter), kleingeschrieben.
    fn verbindungen(&self) -> impl Iterator<Item = (String, Bedeutung)> + '_ {
        self.0
            .iter()
            .filter(|r| r.bedeutung.ist_verbindung())
            .map(|r| (normal(&r.muster), r.bedeutung))
            .filter(|(m, _)| !m.is_empty() && !m.contains("jjjj") && !m.contains('…'))
    }

    /// Gilt das Zeilenmuster „Name nach Gebäudezeile = Nachfolger“?
    pub fn nach_gebaeude(&self) -> bool {
        self.0
            .iter()
            .any(|r| r.bedeutung == Bedeutung::NachfolgerNachGebaeude)
    }

    /// Folge jeder Besitzer-Nennung einer Fundstelle aus ihrem Originaltext.
    ///
    /// `zeilen`: der Originaltext zeilenweise, Zellen mit Tab getrennt. `besitzer`: je Nennung
    /// in der Reihenfolge der Quelle die Zeile, in der sie steht, und ihr Name wie geschrieben.
    /// `gebaeude`: Bezeichnungen der Gebäude der Fundstelle. Die erste Nennung hat nie eine
    /// Folge; danach gilt das letzte Verbindungswort zwischen zwei Namen („und“, „nun“, auch
    /// am Ende der vorigen oder am Anfang der Namenszeile), sonst das Zeilenmuster: steht der
    /// Name in einer eigenen Zeile ohne Gebäude nach einer Gebäudezeile, ist er Nachfolger.
    pub fn folge_bestimmen(
        &self,
        zeilen: &[&str],
        besitzer: &[(usize, &str)],
        gebaeude: &[&str],
    ) -> Vec<Option<Folge>> {
        let mut aus = vec![None; besitzer.len()];
        for k in 1..besitzer.len() {
            let (a, name_a) = besitzer[k - 1];
            let (b, name_b) = besitzer[k];
            let mut folge = self.hinten(name_a).and_then(|(x, _)| x.folge());
            if b > a {
                for z in zeilen.iter().take(b).skip(a + 1) {
                    for zelle in z.split('\t').map(str::trim).filter(|c| !c.is_empty()) {
                        if let Some(t) = self.zeile(zelle)
                            && t.regel.bedeutung.ist_verbindung()
                        {
                            folge = t.regel.bedeutung.folge();
                        }
                    }
                }
            }
            if let Some(z) = zeilen.get(b) {
                let zelle = z
                    .split('\t')
                    .map(str::trim)
                    .find(|c| !c.is_empty() && name_b.split_whitespace().all(|w| c.contains(w)))
                    .or_else(|| {
                        z.split('\t')
                            .map(str::trim)
                            .find(|c| c.ends_with(name_b.trim()))
                    });
                if let Some((x, _)) = zelle.and_then(|c| self.vorn(c)) {
                    folge = x.folge();
                }
            }
            if folge.is_none()
                && self.nach_gebaeude()
                && b > a
                && zeilen
                    .get(b)
                    .is_some_and(|z| !ist_gebaeudezeile(z, gebaeude))
                && zeilen
                    .iter()
                    .take(b)
                    .skip(a)
                    .any(|z| ist_gebaeudezeile(z, gebaeude))
            {
                folge = Some(Folge::Nachfolger);
            }
            aus[k] = folge;
        }
        aus
    }
}

/// Bezeichnung ohne angehängte Nebennummer („Scheuer (Nr. 306)“).
fn bezeichnung(g: &str) -> String {
    normal(g.split(" (Nr. ").next().unwrap_or(g))
}

/// Enthält die Zeile eine Zelle mit einem Gebäude der Fundstelle?
fn ist_gebaeudezeile(zeile: &str, gebaeude: &[&str]) -> bool {
    let namen: Vec<String> = gebaeude.iter().map(|g| bezeichnung(g)).collect();
    zeile.split('\t').any(|zelle| {
        let c = normal(&AUFZAEHLUNG.replace(zelle.trim(), ""));
        if c.is_empty() {
            return false;
        }
        let erstes = |s: &str| s.split(' ').next().unwrap_or("").to_string();
        namen.iter().any(|g| {
            c == *g
                || c.starts_with(g.as_str())
                || (g.starts_with(c.as_str()) && c.chars().count() >= 4)
                || (erstes(&c) == erstes(g) && erstes(g).chars().count() >= 3)
        })
    })
}

/// Rollen, die einen Übergang beschreiben und nicht in der Folge stehen.
const UEBERGANG: [&str; 2] = ["Eintritt", "Austritt"];

/// Zeile im Originaltext, in der ein Name steht (ab Zeile `ab`), und die Zelle dort.
/// Findet sich der volle Wortlaut nicht (etwa weil der Beruf aus der Folgezeile angehängt
/// wurde), wird es mit kürzeren Anfängen versucht, aber nie mit weniger als zwei Wörtern.
fn zeile_des_namens<'z>(zeilen: &[&'z str], ab: usize, name: &str) -> Option<(usize, &'z str)> {
    let woerter: Vec<&str> = name.split_whitespace().collect();
    if woerter.is_empty() {
        return None;
    }
    let mut laenge = woerter.len();
    loop {
        let suche = woerter[..laenge].join(" ");
        for (i, z) in zeilen.iter().enumerate().skip(ab) {
            if let Some(zelle) = z.split('\t').map(str::trim).find(|c| c.contains(&suche)) {
                return Some((i, zelle));
            }
        }
        if laenge <= 2 {
            return None;
        }
        laenge -= 1;
    }
}

/// Originaltext zeilenweise, Nennungen mit ihrer Zeile, Gebäude einer Fundstelle.
type Original = (Vec<String>, Vec<Gelesen>, Vec<String>);

/// Eine Nennung einer Fundstelle beim Deuten aus dem Original.
struct Gelesen {
    ereignis: i64,
    folge: Option<Folge>,
    zeile: usize,
    zelle: String,
}

/// Die Nennungen einer Fundstelle (ohne Übergänge) mit ihrer Zeile im Originaltext und die
/// Gebäude. `None`, wenn es keinen Originaltext gibt oder sich ein Name nicht finden lässt.
fn lesen(tx: &Transaction<'_>, fundstelle: i64) -> Result<Option<Original>> {
    let original: Option<String> = tx
        .query_row(
            "SELECT originaltext FROM citations WHERE id = ?1",
            [fundstelle],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    let Some(original) = original else {
        return Ok(None);
    };
    let zeilen: Vec<String> = original.split('\n').map(str::to_string).collect();
    let mut stmt = tx.prepare_cached(
        "SELECT e.id, e.typ, coalesce(e.name_original, trim(p.vorname || ' ' || p.nachname)), \
         e.folge FROM event_citations ec JOIN events e ON e.id = ec.event_id \
         JOIN persons p ON p.id = e.person_id WHERE ec.citation_id = ?1 \
         ORDER BY e.reihenfolge, e.id",
    )?;
    let roh: Vec<(i64, String, String, Option<String>)> = stmt
        .query_map([fundstelle], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let z: Vec<&str> = zeilen.iter().map(String::as_str).collect();
    let mut gelesen = Vec::new();
    let mut ab = 0;
    for (ereignis, typ, name, folge) in roh {
        if UEBERGANG.contains(&typ.as_str()) {
            continue;
        }
        let Some((zeile, zelle)) = zeile_des_namens(&z, ab, &name) else {
            return Ok(None);
        };
        ab = zeile;
        gelesen.push(Gelesen {
            ereignis,
            folge: folge.as_deref().and_then(Folge::aus_text),
            zeile,
            zelle: zelle.to_string(),
        });
    }
    let mut stmt =
        tx.prepare_cached("SELECT bezeichnung FROM buildings WHERE citation_id = ?1 ORDER BY id")?;
    let gebaeude: Vec<String> = stmt
        .query_map([fundstelle], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Some((zeilen, gelesen, gebaeude)))
}

/// Bestimmt die Folge der Nennungen einer Fundstelle aus ihrem Originaltext und setzt sie,
/// wo sie noch fehlt (eine gesetzte Folge bleibt). Gibt die Zahl der gesetzten zurück.
pub(crate) fn folge_aus_original(
    tx: &Transaction<'_>,
    fundstelle: i64,
    regeln: &Zuordnungsregeln,
) -> Result<usize> {
    let Some((zeilen, gelesen, gebaeude)) = lesen(tx, fundstelle)? else {
        return Ok(0);
    };
    if gelesen.len() < 2 {
        return Ok(0);
    }
    let z: Vec<&str> = zeilen.iter().map(String::as_str).collect();
    let besitzer: Vec<(usize, &str)> = gelesen
        .iter()
        .map(|g| (g.zeile, g.zelle.as_str()))
        .collect();
    let g: Vec<&str> = gebaeude.iter().map(String::as_str).collect();
    let mut gesetzt = 0;
    for (n, folge) in gelesen
        .iter()
        .zip(regeln.folge_bestimmen(&z, &besitzer, &g))
    {
        if let (None, Some(f)) = (n.folge, folge) {
            tx.execute(
                "UPDATE events SET folge = ?1 WHERE id = ?2",
                params![f.als_text(), n.ereignis],
            )?;
            gesetzt += 1;
        }
    }
    Ok(gesetzt)
}

/// Was eine Regel an einer Fundstelle bewirkt, deren Zeile `zeile` nicht zugeordnet war.
pub(crate) enum Wirkung {
    /// Keine Regel passt: der Grund bleibt offen.
    Keine,
    /// Erledigt (Folge gesetzt, Zusatz angehängt).
    Erledigt,
    /// Erledigt; dieser Text kommt in die Bemerkung der Fundstelle.
    Bemerkung(String),
}

/// Wendet die passende Regel auf eine nicht zugeordnete Zeile einer Fundstelle an.
pub(crate) fn regel_anwenden(
    tx: &Transaction<'_>,
    fundstelle: i64,
    zeile: &str,
    regeln: &Zuordnungsregeln,
) -> Result<Wirkung> {
    let Some(t) = regeln.zeile(zeile) else {
        return Ok(Wirkung::Keine);
    };
    Ok(match t.regel.bedeutung {
        Bedeutung::Nachfolger | Bedeutung::Gemeinsam | Bedeutung::NachfolgerNachGebaeude => {
            folge_aus_original(tx, fundstelle, regeln)?;
            Wirkung::Erledigt
        }
        Bedeutung::Dieselbe | Bedeutung::Bemerkung => Wirkung::Bemerkung(zeile.trim().to_string()),
        Bedeutung::Abgang => Wirkung::Bemerkung(match t.jahr {
            Some(j) => format!("abgegangen {j}"),
            None => zeile.trim().to_string(),
        }),
        Bedeutung::Erben => {
            // die Nennung vor der Zeile bekommt den Zusatz
            let vorige = lesen(tx, fundstelle)?.and_then(|(zeilen, gelesen, _)| {
                let hier = zeilen
                    .iter()
                    .position(|z| z.split('\t').any(|c| normal(c) == normal(zeile)))?;
                gelesen.into_iter().rev().find(|g| g.zeile < hier)
            });
            match vorige {
                Some(g) => {
                    tx.execute(
                        "UPDATE events SET zusatz = CASE WHEN coalesce(zusatz, '') = '' THEN ?1 \
                         ELSE zusatz || ', ' || ?1 END WHERE id = ?2",
                        params![zeile.trim(), g.ereignis],
                    )?;
                    Wirkung::Erledigt
                }
                None => Wirkung::Bemerkung(zeile.trim().to_string()),
            }
        }
    })
}

/// Was `regeln_anwenden` an einer bestehenden Projektdatei geändert hat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Neudeutung {
    /// Nennungen, deren Folge (gemeinsam, Nachfolger) jetzt gesetzt ist.
    pub folgen: usize,
    /// Fundstellen, in denen eine nicht zugeordnete Zeile nach einer Regel erledigt ist.
    pub zeilen_erledigt: usize,
    /// Neue Prüfgründe „Genitiv-s?“.
    pub genitiv: usize,
}

impl Projekt {
    /// Wendet die Zuordnungsregeln auf eine bestehende Projektdatei an (Neu-Deutung ohne
    /// Neuaufbau): setzt die Folge der Nennungen aus dem Originaltext, wo sie fehlt, und
    /// erledigt nicht zugeordnete Zeilen, auf die eine Regel passt. Personen, Zusammen-
    /// führungen, „verschieden“, Vater und Sohn, Zuordnungen und geprüfte Fundstellen bleiben
    /// unberührt; eine gesetzte Folge wird nie überschrieben. Ein zweiter Lauf ändert nichts.
    pub fn regeln_anwenden(&mut self) -> Result<Neudeutung> {
        let regeln = self.zuordnungsregeln()?;
        let offene: Vec<i64> = self
            .offene(None)?
            .into_iter()
            .filter(|f| {
                f.gruende.iter().any(|g| {
                    let z = crate::pruefarten::zerlegen(g);
                    z.art == crate::pruefarten::ART_ZEILE
                        && z.detail.is_some_and(|d| regeln.zeile(&d).is_some())
                })
            })
            .map(|f| f.id)
            .collect();
        self.transaktion(|s| {
            let mut bilanz = Neudeutung::default();
            let ids: Vec<i64> = s
                .tx
                .prepare("SELECT id FROM citations WHERE originaltext IS NOT NULL ORDER BY id")?
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            for id in ids {
                bilanz.folgen += folge_aus_original(&s.tx, id, &regeln)?;
            }
            for id in offene {
                if crate::pruefarten::erledigen_in(
                    &s.tx,
                    id,
                    crate::pruefarten::ART_ZEILE,
                    None,
                    crate::PruefRegel::Zuordnung,
                    &regeln,
                    false,
                )? {
                    bilanz.zeilen_erledigt += 1;
                }
            }
            bilanz.genitiv = crate::zusatz::genitiv_nachtragen(&s.tx)?;
            Ok(bilanz)
        })
    }

    /// Die Zuordnungsregeln des Projekts in ihrer Reihenfolge.
    pub fn zuordnungsregeln(&self) -> Result<Zuordnungsregeln> {
        let mut stmt = self.conn.prepare(
            "SELECT id, muster, bedeutung FROM zuordnungsregeln ORDER BY reihenfolge, id",
        )?;
        let liste = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .filter_map(|(id, muster, b)| {
                Some(Zuordnungsregel {
                    id,
                    muster,
                    bedeutung: Bedeutung::aus_text(&b)?,
                })
            })
            .collect();
        Ok(Zuordnungsregeln(liste))
    }

    /// Legt eine Regel an (`id` = `None`, sie kommt ans Ende) oder ändert eine bestehende.
    pub fn regel_speichern(
        &mut self,
        id: Option<i64>,
        muster: &str,
        bedeutung: Bedeutung,
    ) -> Result<i64> {
        regel_speichern_in(&self.conn, id, muster, bedeutung)
    }

    /// Löscht eine Regel.
    pub fn regel_loeschen(&mut self, id: i64) -> Result<()> {
        regel_loeschen_in(&self.conn, id)
    }
}

/// Siehe [`Projekt::regel_speichern`].
pub(crate) fn regel_speichern_in(
    conn: &rusqlite::Connection,
    id: Option<i64>,
    muster: &str,
    bedeutung: Bedeutung,
) -> Result<i64> {
    let muster = muster.split_whitespace().collect::<Vec<_>>().join(" ");
    if muster.is_empty() {
        return Err(Fehler::Ungueltig(
            tr!(
                "Bitte ein Muster angeben, etwa „nun“ oder „abg. JJJJ“.",
                "Please enter a pattern, for example “nun” or “abg. JJJJ”."
            )
            .into(),
        ));
    }
    if ausdruck(&muster).is_none() {
        return Err(Fehler::Ungueltig(trf!(
            "„{muster}“ lässt sich nicht als Muster lesen.",
            "“{muster}” cannot be read as a pattern."
        )));
    }
    match id {
        Some(id) => {
            let n = conn.execute(
                "UPDATE zuordnungsregeln SET muster = ?1, bedeutung = ?2 WHERE id = ?3",
                params![muster, bedeutung.als_text(), id],
            )?;
            if n == 0 {
                return Err(Fehler::Ungueltig(
                    tr!(
                        "Diese Regel gibt es nicht mehr.",
                        "This rule no longer exists."
                    )
                    .into(),
                ));
            }
            Ok(id)
        }
        None => {
            conn.execute(
                "INSERT INTO zuordnungsregeln (muster, bedeutung, reihenfolge) VALUES \
                     (?1, ?2, (SELECT coalesce(max(reihenfolge), 0) + 1 FROM zuordnungsregeln))",
                params![muster, bedeutung.als_text()],
            )?;
            Ok(conn.last_insert_rowid())
        }
    }
}

pub(crate) fn regel_loeschen_in(conn: &rusqlite::Connection, id: i64) -> Result<()> {
    conn.execute("DELETE FROM zuordnungsregeln WHERE id = ?1", [id])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn regeln() -> Zuordnungsregeln {
        Zuordnungsregeln::vorgaben()
    }

    #[test]
    fn neues_projekt_hat_die_vorgaben() {
        let d = tempfile::tempdir().unwrap();
        let p = Projekt::neu(&d.path().join("r.hausgeschichte")).unwrap();
        let im_projekt = p.zuordnungsregeln().unwrap();
        let ohne_id: Vec<(String, Bedeutung)> = im_projekt
            .0
            .iter()
            .map(|r| (r.muster.clone(), r.bedeutung))
            .collect();
        let vorgaben: Vec<(String, Bedeutung)> = regeln()
            .0
            .into_iter()
            .map(|r| (r.muster, r.bedeutung))
            .collect();
        assert_eq!(ohne_id, vorgaben, "Schema 5 und VORGABEN stimmen überein");
    }

    #[test]
    fn ganze_zeile_mit_jahr_und_rest() {
        let r = regeln();
        let t = r.zeile("Abg. 1805").unwrap();
        assert_eq!(t.regel.bedeutung, Bedeutung::Abgang);
        assert_eq!(t.jahr, Some(1805));
        assert_eq!(r.zeile("1805 abg.").unwrap().jahr, Some(1805));
        assert_eq!(
            r.zeile("  nun ").unwrap().regel.bedeutung,
            Bedeutung::Nachfolger
        );
        assert_eq!(
            r.zeile("und").unwrap().regel.bedeutung,
            Bedeutung::Gemeinsam
        );
        assert_eq!(
            r.zeile("siehe fortl. N. 238").unwrap().regel.bedeutung,
            Bedeutung::Bemerkung
        );
        assert_eq!(
            r.zeile("derselbe").unwrap().regel.bedeutung,
            Bedeutung::Dieselbe
        );
        assert!(r.zeile("Adam Reusner").is_none());
        assert!(r.zeile("siehe").is_none(), "„…“ verlangt Text");
        assert!(
            r.zeile("Name nach Gebäudezeile").is_none(),
            "Zeilenmuster passt auf keinen Text"
        );
    }

    #[test]
    fn verbindungswort_vorn_und_hinten() {
        let r = regeln();
        assert_eq!(
            r.vorn("nun Adam Reusner"),
            Some((Bedeutung::Nachfolger, "Adam Reusner"))
        );
        assert_eq!(
            r.vorn("Nunc Georg Weber"),
            Some((Bedeutung::Nachfolger, "Georg Weber"))
        );
        assert_eq!(r.vorn("Nunnenmacher Georg"), None);
        assert_eq!(
            r.vorn("nunc. Niklaus Bauer"),
            Some((Bedeutung::Nachfolger, "Niklaus Bauer"))
        );
        assert!(r.zeile("nunc.").is_some());
        assert_eq!(
            r.hinten("Joseph Hepp und"),
            Some((Bedeutung::Gemeinsam, "Joseph Hepp"))
        );
        assert_eq!(
            r.hinten("Georg Günter u."),
            Some((Bedeutung::Gemeinsam, "Georg Günter"))
        );
        assert_eq!(r.hinten("Georg Kunz"), None);
        assert_eq!(r.hinten("und"), None, "ganze Zeile ist kein Ende");
    }

    /// Haus 108 in B VII 4: Hepp und Miltenberger, nun Reusner und Scheiner, dann Haas.
    #[test]
    fn folge_haus_108() {
        let original = "108\t54\tJoseph Hepp\n\t\tBauer\n\t\tund\n\t\tJoseph Miltenberger\n\t\tBauer\n\
             \t\tWohnhaus\t200\t1. Oktober 1817\n\t\tNebengebäude\t200\t„\n\t\tScheuer\t110\t„\n\
             \t\tStallung in der\t90\t„\n\t\tLanggasse\n\t\tnun\n\t\tAdam Reusner\n\t\tund\n\
             \t\tJohann Scheiner\n\t\tAnton Haas";
        let zeilen: Vec<&str> = original.split('\n').collect();
        let besitzer = [
            (0, "Joseph Hepp"),
            (3, "Joseph Miltenberger"),
            (11, "Adam Reusner"),
            (13, "Johann Scheiner"),
            (14, "Anton Haas"),
        ];
        let gebaeude = ["Wohnhaus", "Nebengebäude", "Scheuer", "Stallung in der"];
        assert_eq!(
            regeln().folge_bestimmen(&zeilen, &besitzer, &gebaeude),
            [
                None,
                Some(Folge::Gemeinsam),
                Some(Folge::Nachfolger),
                Some(Folge::Gemeinsam),
                None
            ]
        );
    }

    #[test]
    fn name_nach_gebaeudezeile_ist_nachfolger() {
        let zeilen = [
            "302\t155\tDaniel Kreuzer",
            "\t\tBüttner",
            "\t\tWohnhaus\t140\t2. Juni 1830",
            "\t\tAndreas Mai",
        ];
        let besitzer = [(0, "Daniel Kreuzer"), (3, "Andreas Mai")];
        let r = regeln();
        assert_eq!(
            r.folge_bestimmen(&zeilen, &besitzer, &["Wohnhaus"]),
            [None, Some(Folge::Nachfolger)]
        );
        // ohne das Zeilenmuster: nicht bestimmt
        let ohne = Zuordnungsregeln(
            r.0.into_iter()
                .filter(|x| x.bedeutung != Bedeutung::NachfolgerNachGebaeude)
                .collect(),
        );
        assert_eq!(
            ohne.folge_bestimmen(&zeilen, &besitzer, &["Wohnhaus"]),
            [None, None]
        );
    }

    #[test]
    fn name_in_gebaeudezeile_ist_kein_nachfolger() {
        // B VII 5: je Gebäude ein Besitzer in derselben Zeile
        let zeilen = [
            "\t108\ta. Wohnhaus\t400\tClaus Reins Töchter",
            "\t\tb. Wohnhaus klein neu\t200\tMichel Knüttel",
        ];
        let besitzer = [(0, "Claus Reins Töchter"), (1, "Michel Knüttel")];
        assert_eq!(
            regeln().folge_bestimmen(&zeilen, &besitzer, &["Wohnhaus", "Wohnhaus klein neu"]),
            [None, None]
        );
    }

    #[test]
    fn und_am_ende_und_nun_am_anfang() {
        let zeilen = [
            "\t\tJoseph Hepp und",
            "\t\tJoseph Kunz",
            "\t\tnun Georg Weber",
        ];
        let besitzer = [
            (0, "Joseph Hepp und"),
            (1, "Joseph Kunz"),
            (2, "Georg Weber"),
        ];
        assert_eq!(
            regeln().folge_bestimmen(&zeilen, &besitzer, &[]),
            [None, Some(Folge::Gemeinsam), Some(Folge::Nachfolger)]
        );
    }

    #[test]
    fn regeln_bearbeiten() {
        let d = tempfile::tempdir().unwrap();
        let mut p = Projekt::neu(&d.path().join("r.hausgeschichte")).unwrap();
        let n = p.zuordnungsregeln().unwrap().0.len();
        let id = p
            .regel_speichern(None, " Wittib  Erben ", Bedeutung::Erben)
            .unwrap();
        let r = p.zuordnungsregeln().unwrap();
        assert_eq!(r.0.len(), n + 1);
        assert_eq!(r.0.last().unwrap().muster, "Wittib Erben");
        assert_eq!(
            r.zeile("wittib erben").unwrap().regel.bedeutung,
            Bedeutung::Erben
        );
        p.regel_speichern(Some(id), "Wittib Erben", Bedeutung::Bemerkung)
            .unwrap();
        assert_eq!(
            p.zuordnungsregeln().unwrap().0.last().unwrap().bedeutung,
            Bedeutung::Bemerkung
        );
        assert!(p.regel_speichern(None, "  ", Bedeutung::Erben).is_err());
        p.regel_loeschen(id).unwrap();
        assert_eq!(p.zuordnungsregeln().unwrap().0.len(), n);
    }

    /// Eine Fundstelle wie aus einem älteren Import: Namen ohne Folge, „und“ als Prüfgrund.
    fn alte_fundstelle(
        p: &mut Projekt,
        nr: &str,
        original: &str,
        gruende: &[&str],
        namen: &[&str],
        gebaeude: &[&str],
    ) -> i64 {
        use crate::*;
        p.transaktion(|s| {
            let q = s.quelle_anlegen(&NeueQuelle {
                titel: format!("Quelle {nr}"),
                ..Default::default()
            })?;
            let h = s.haus(nr)?;
            let f = s.fundstelle_anlegen(&NeueFundstelle {
                quelle: q,
                haus: Some(h),
                angabe: format!("Nr. {nr}"),
                originaltext: Some(original.into()),
                zeilen: None,
                pruefgruende: gruende.iter().map(|g| g.to_string()).collect(),
                lage: None,
                bemerkung: None,
            })?;
            for (i, name) in namen.iter().enumerate() {
                let (vor, nach) = name.split_once(' ').unwrap();
                let person = s.person_im_haus(
                    h,
                    &NeuePerson {
                        vorname: vor.into(),
                        nachname: nach.into(),
                        ..Default::default()
                    },
                )?;
                s.ereignis_anlegen(
                    &NeuesEreignis {
                        person,
                        haus: Some(h),
                        typ: "Besitzer".into(),
                        jahr: None,
                        datum_text: None,
                        datum: None,
                        reihenfolge: Some(i as u32 + 1),
                        name_original: Some((*name).into()),
                        beruf: None,
                        zusatz: None,
                        notizen: None,
                        folge: None,
                    },
                    f,
                )?;
            }
            for g in gebaeude {
                s.gebaeude_anlegen(&NeuesGebaeude {
                    fundstelle: f,
                    haus: Some(h),
                    bezeichnung: (*g).into(),
                    wert_fl: None,
                    wert_text: None,
                    datum_text: None,
                    datum: None,
                })?;
            }
            Ok(f.0)
        })
        .unwrap()
    }

    const ORIGINAL_108: &str = "108\t54\tJoseph Hepp\n\t\tBauer\n\t\tund\n\t\tJoseph Miltenberger\n\t\tBauer\n\t\tWohnhaus\t200\t1. Oktober 1817\n\t\tLanggasse\n\t\tnun\n\t\tAdam Reusner\n\t\tund\n\t\tJohann Scheiner\n\t\tAnton Haas";
    const NAMEN_108: [&str; 5] = [
        "Joseph Hepp Bauer",
        "Joseph Miltenberger Bauer",
        "Adam Reusner",
        "Johann Scheiner",
        "Anton Haas",
    ];

    fn folgen_der_fundstelle(p: &Projekt, f: i64) -> Vec<Option<Folge>> {
        p.fundstelle(f)
            .unwrap()
            .unwrap()
            .nennungen
            .iter()
            .map(|n| n.folge)
            .collect()
    }

    #[test]
    fn zeile_und_nach_regel_erledigen() {
        use crate::PruefRegel;
        use crate::pruefarten::ART_ZEILE;
        let d = tempfile::tempdir().unwrap();
        let mut p = Projekt::neu(&d.path().join("r.hausgeschichte")).unwrap();
        let f = alte_fundstelle(
            &mut p,
            "108",
            ORIGINAL_108,
            &["Zeile nicht zugeordnet: und"],
            &NAMEN_108,
            &["Wohnhaus"],
        );
        assert_eq!(
            p.pruefregeln(ART_ZEILE, Some("und")).unwrap()[0],
            PruefRegel::Zuordnung,
            "die Regel ist der Vorschlag"
        );
        assert_eq!(
            p.pruefregeln(ART_ZEILE, Some("Armen Haus genannt"))
                .unwrap()[0],
            PruefRegel::AlsBemerkung
        );
        let g = p.pruefgruppen(None).unwrap();
        assert_eq!(g[0].untergruppen[0].regel, Some(Bedeutung::Gemeinsam));
        let n = p
            .pruefgrund_erledigen(&[f], ART_ZEILE, Some("und"), PruefRegel::Zuordnung)
            .unwrap();
        assert_eq!(n, 1);
        assert_eq!(
            folgen_der_fundstelle(&p, f),
            [
                None,
                Some(Folge::Gemeinsam),
                Some(Folge::Nachfolger),
                Some(Folge::Gemeinsam),
                None
            ]
        );
        let fs = p.fundstelle(f).unwrap().unwrap();
        assert!(!fs.status_pruefen);
        let stufen: Vec<Vec<String>> =
            crate::folge::stufen(&p.haus_ansicht("108").unwrap().unwrap().besitzerfolge())
                .iter()
                .map(|s| s.iter().map(|b| b.name.clone()).collect())
                .collect();
        assert_eq!(stufen.len(), 3, "{stufen:?}");
    }

    #[test]
    fn abgang_als_bemerkung() {
        use crate::PruefRegel;
        use crate::pruefarten::ART_ZEILE;
        let d = tempfile::tempdir().unwrap();
        let mut p = Projekt::neu(&d.path().join("r.hausgeschichte")).unwrap();
        let f = alte_fundstelle(
            &mut p,
            "20",
            "20\t1\tGeorg Rhein\tEin Haus\t80\n\t\t\tAbg. 1805",
            &["Zeile nicht zugeordnet: Abg. 1805"],
            &["Georg Rhein"],
            &["Ein Haus"],
        );
        p.pruefgrund_erledigen(&[f], ART_ZEILE, None, PruefRegel::Zuordnung)
            .unwrap();
        assert_eq!(
            p.fundstelle(f).unwrap().unwrap().bemerkung.as_deref(),
            Some("abgegangen 1805")
        );
    }

    /// Neu-Deutung einer älteren Datei: Folgen und Zeilen, Entscheidungen bleiben.
    #[test]
    fn regeln_auf_bestehende_datei_anwenden() {
        let d = tempfile::tempdir().unwrap();
        let mut p = Projekt::neu(&d.path().join("r.hausgeschichte")).unwrap();
        let f = alte_fundstelle(
            &mut p,
            "108",
            ORIGINAL_108,
            &["Zeile nicht zugeordnet: und", "Hausnummer außer der Reihe"],
            &NAMEN_108,
            &["Wohnhaus"],
        );
        let g = alte_fundstelle(
            &mut p,
            "20",
            "20\tGeorg Rhein\tEin Haus\n\t\tAbg. 1805",
            &["Zeile nicht zugeordnet: Abg. 1805"],
            &["Georg Rhein"],
            &["Ein Haus"],
        );
        // eine Entscheidung des Nutzers: zwei Personen als verschieden markiert
        let personen: Vec<i64> = p
            .fundstelle(f)
            .unwrap()
            .unwrap()
            .nennungen
            .iter()
            .map(|n| n.person_id)
            .collect();
        p.als_verschieden(&personen[..2]).unwrap();
        let b = p.regeln_anwenden().unwrap();
        assert_eq!(b.folgen, 3);
        assert_eq!(b.zeilen_erledigt, 2);
        assert_eq!(
            folgen_der_fundstelle(&p, f),
            [
                None,
                Some(Folge::Gemeinsam),
                Some(Folge::Nachfolger),
                Some(Folge::Gemeinsam),
                None
            ]
        );
        let fs = p.fundstelle(f).unwrap().unwrap();
        assert_eq!(
            fs.pruefgruende,
            ["Hausnummer außer der Reihe"],
            "andere Gründe bleiben"
        );
        assert_eq!(
            p.fundstelle(g).unwrap().unwrap().bemerkung.as_deref(),
            Some("abgegangen 1805")
        );
        let verschieden: i64 = p
            .conn
            .query_row("SELECT count(*) FROM personen_verschieden", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(verschieden, 1);
        assert_eq!(
            p.regeln_anwenden().unwrap(),
            Neudeutung::default(),
            "zweiter Lauf"
        );
    }
}
