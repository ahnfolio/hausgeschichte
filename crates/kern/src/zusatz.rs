//! Zusätze am Namen, die über die Person entscheiden: „alt“ und „jung“ (Vater und Sohn
//! gleichen Namens) und das Genitiv-s („Klaus Reins Haus“ meint Klaus Rein).

use std::collections::HashMap;

/// Der Ältere oder der Jüngere zweier gleichnamiger Personen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Generation {
    /// „alt“, „der Alt“, „d. Ä.“, „sen.“, „senior“: meist der Vater.
    Alt,
    /// „jung“, „der Jung“, „d. J.“, „jun.“, „junior“: meist der Sohn.
    Jung,
}

/// Schreibungen von „alt“ (klein, Leerraum zusammengefasst).
const ALT: &[&str] = &[
    "alt", "der alt", "der alte", "d. ä.", "d.ä.", "d. ä", "d.ä", "sen.", "sen", "senior", "sr.",
];

/// Schreibungen von „jung“.
const JUNG: &[&str] = &[
    "jung",
    "der jung",
    "der junge",
    "d. j.",
    "d.j.",
    "d. j",
    "d.j",
    "jun.",
    "jun",
    "junior",
    "jr.",
    "jg.",
    "jg",
    "jgr.",
    "jüngster",
    "jungster",
    "jgster",
];

fn normal(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Alt oder Jung aus einem Zusatz oder Stand („alt“, „Häcker, jung“, „jun.“). Ohne solchen
/// Zusatz `None`, ebenso, wenn beides darin steht.
pub fn generation(zusatz: &str) -> Option<Generation> {
    let t = normal(zusatz);
    let mut gefunden = None;
    // Teile nach Komma; in jedem Teil zählt das Ganze oder sein Ende („Michel Graus jung“)
    for teil in t.split(',').map(str::trim).filter(|x| !x.is_empty()) {
        let woerter: Vec<&str> = teil.split(' ').collect();
        for n in 1..=woerter.len().min(3) {
            let ende = woerter[woerter.len() - n..].join(" ");
            let g = if ALT.contains(&ende.as_str()) {
                Some(Generation::Alt)
            } else if JUNG.contains(&ende.as_str()) {
                Some(Generation::Jung)
            } else {
                None
            };
            if let Some(g) = g {
                if gefunden.is_some_and(|x| x != g) {
                    return None;
                }
                gefunden = Some(g);
            }
        }
    }
    gefunden
}

/// Alt oder Jung aus mehreren Zusätzen einer Person (Stand, Zusatz, Zusätze der Nennungen);
/// widersprechen sie sich, `None`.
pub fn generation_aus<'a>(zusaetze: impl IntoIterator<Item = &'a str>) -> Option<Generation> {
    let mut gefunden = None;
    for z in zusaetze {
        if let Some(g) = generation(z) {
            if gefunden.is_some_and(|x| x != g) {
                return None;
            }
            gefunden = Some(g);
        }
    }
    gefunden
}

/// Alt oder Jung jeder Person, die einen solchen Zusatz trägt (Stand, Zusatz der Person oder
/// einer ihrer Nennungen); Personen mit widersprüchlichen Zusätzen fehlen.
pub(crate) fn generationen(conn: &rusqlite::Connection) -> crate::Result<HashMap<i64, Generation>> {
    let mut stmt = conn.prepare(
        "SELECT id, stand FROM persons WHERE stand IS NOT NULL \
         UNION ALL SELECT id, zusatz FROM persons WHERE zusatz IS NOT NULL \
         UNION ALL SELECT person_id, zusatz FROM events WHERE zusatz IS NOT NULL",
    )?;
    let mut stand: HashMap<i64, Option<Generation>> = HashMap::new();
    let mut zeilen = stmt.query([])?;
    while let Some(z) = zeilen.next()? {
        let text: String = z.get(1)?;
        let Some(g) = generation(&text) else { continue };
        stand
            .entry(z.get(0)?)
            .and_modify(|x| {
                if *x != Some(g) {
                    *x = None;
                }
            })
            .or_insert(Some(g));
    }
    Ok(stand
        .into_iter()
        .filter_map(|(id, g)| Some((id, g?)))
        .collect())
}

/// Verschiedene Personen nach dem Zusatz: der eine „alt“, der andere „jung“.
pub fn alt_und_jung(a: Option<Generation>, b: Option<Generation>) -> bool {
    matches!((a, b), (Some(x), Some(y)) if x != y)
}

/// Wörter, die einen Besitz anzeigen: steht eines beim Namen, ist ein -s am Nachnamen
/// eher ein Genitiv („Klaus Reins Haus“, „Georg Webers Erben“).
pub const BESITZBEZUG: &[&str] = &[
    "haus", "hauß", "hof", "erben", "wittib", "witwe", "wittwe", "wwe.", "we.", "wt.", "kinder",
    "töchter", "tochter",
];

/// Nachnamen auf -s, die nie ein Genitiv sind (sonst nur „belassen“ beim Prüfen).
const NIE_GENITIV: &[&str] = &["fuchs", "ochs", "dachs", "wachs", "lux", "voss"];

/// Steht ein Besitzbezug im Text (als eigenes Wort)?
pub fn hat_besitzbezug(text: &str) -> bool {
    text.split(|c: char| c.is_whitespace() || c == ',' || c == '(' || c == ')')
        .map(str::to_lowercase)
        .any(|w| BESITZBEZUG.contains(&w.as_str()))
}

/// Der Nachname ohne Genitiv-s, wenn das -s einer sein kann: Der Nachname endet auf -s nach
/// einem Mitlaut (nicht „Haas“, „Kraus“, „Weiß“), und beim Namen steht ein Besitzbezug
/// (`besitzbezug`) oder den Namen ohne -s gibt es im Projekt (`bekannt`). Nie automatisch
/// kürzen: das Ergebnis ist ein Vorschlag für den Prüfgrund „Genitiv-s?“.
pub fn genitiv_s(
    nachname: &str,
    besitzbezug: bool,
    bekannt: impl Fn(&str) -> bool,
) -> Option<String> {
    let n = nachname.trim();
    let zeichen: Vec<char> = n.chars().collect();
    let [.., vor, 's'] = zeichen.as_slice() else {
        return None;
    };
    if zeichen.len() < 4
        || "aeiouäöüyAEIOUÄÖÜYsß".contains(*vor)
        || !vor.is_alphabetic()
        || NIE_GENITIV.contains(&n.to_lowercase().as_str())
    {
        return None;
    }
    let stamm: String = zeichen[..zeichen.len() - 1].iter().collect();
    (besitzbezug || bekannt(&stamm)).then_some(stamm)
}

impl crate::Projekt {
    /// Alle Nachnamen des Projekts, kleingeschrieben (für „gibt es den Namen ohne -s?“).
    pub fn nachnamen(&self) -> crate::Result<std::collections::HashSet<String>> {
        let mut stmt = self.conn.prepare("SELECT DISTINCT nachname FROM persons")?;
        let liste = stmt
            .query_map([], |r| r.get::<_, String>(0))?
            .map(|n| n.map(|n| n.to_lowercase()))
            .collect::<rusqlite::Result<_>>()?;
        Ok(liste)
    }
}

/// Fügt bei bestehenden Nennungen den Prüfgrund „Genitiv-s?“ hinzu (Neu-Deutung). Nur in
/// Fundstellen, die noch zu prüfen oder unberührt sind: Was jemand geprüft oder nach einer
/// Regel erledigt hat, öffnet sich nicht wieder. Gibt die Zahl der neuen Gründe zurück.
pub(crate) fn genitiv_nachtragen(tx: &rusqlite::Transaction<'_>) -> crate::Result<usize> {
    let bekannt: std::collections::HashSet<String> = tx
        .prepare("SELECT DISTINCT lower(nachname) FROM persons")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut stmt = tx.prepare(
        "SELECT c.id, p.nachname, coalesce(e.name_original, ''), coalesce(e.zusatz, ''), \
         coalesce(p.zusatz, ''), coalesce(p.stand, '') \
         FROM citations c JOIN event_citations ec ON ec.citation_id = c.id \
         JOIN events e ON e.id = ec.event_id JOIN persons p ON p.id = e.person_id \
         WHERE e.typ NOT IN ('Eintritt', 'Austritt') \
         AND c.id NOT IN (SELECT id FROM lesepult_fundstellen) AND (c.status = 'pruefen' \
           OR (c.pruefgrund IS NULL AND coalesce(c.notizen, '') = '')) \
         AND coalesce(c.pruefgrund, '') NOT LIKE '%Genitiv-s?%' \
         AND coalesce(c.notizen, '') NOT LIKE '%Genitiv-s?%' ORDER BY c.id, e.id",
    )?;
    type Zeile = (i64, String, String, String, String, String);
    let zeilen: Vec<Zeile> = stmt
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut neu = 0;
    for (id, nachname, original, z1, z2, z3) in zeilen {
        let bezug = [&original, &z1, &z2, &z3]
            .into_iter()
            .any(|t| hat_besitzbezug(t));
        let Some(stamm) = genitiv_s(&nachname, bezug, |x| bekannt.contains(&x.to_lowercase()))
        else {
            continue;
        };
        let grund = genitiv_grund(&nachname, &stamm, &original);
        let n = tx.execute(
            "UPDATE citations SET status = 'pruefen', \
             pruefgrund = CASE WHEN pruefgrund IS NULL THEN ?1 ELSE pruefgrund || '; ' || ?1 END \
             WHERE id = ?2 AND coalesce(pruefgrund, '') NOT LIKE '%' || ?1 || '%'",
            rusqlite::params![grund, id],
        )?;
        neu += n;
    }
    Ok(neu)
}

/// Text des Prüfgrunds „Genitiv-s?“ mit Vorschlag, etwa „Genitiv-s?: Reins → Rein“.
pub fn genitiv_grund(nachname: &str, stamm: &str, original: &str) -> String {
    format!("Genitiv-s?: {nachname} → {stamm} („{original}“)")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alt_und_jung_erkennen() {
        for z in [
            "alt",
            "Alt",
            "der Alt",
            "d. Ä.",
            "sen.",
            "Senior",
            "Häcker, alt",
        ] {
            assert_eq!(generation(z), Some(Generation::Alt), "{z}");
        }
        for z in [
            "jung",
            "der Jung",
            "jun.",
            "junior",
            "d. J.",
            "jg.",
            "Michel Graus jung",
        ] {
            assert_eq!(generation(z), Some(Generation::Jung), "{z}");
        }
        for z in ["", "Witwe", "ledig", "Altmann", "Junghans", "alt, jung"] {
            assert_eq!(generation(z), None, "{z}");
        }
        assert_eq!(generation_aus(["ledig", "jun."]), Some(Generation::Jung));
        assert_eq!(generation_aus(["alt", "jung"]), None, "Widerspruch");
        assert!(alt_und_jung(Some(Generation::Alt), Some(Generation::Jung)));
        assert!(!alt_und_jung(Some(Generation::Alt), None));
    }

    #[test]
    fn genitiv_vorschlagen() {
        let bekannt = |s: &str| ["Rein", "Kilian"].contains(&s);
        assert_eq!(genitiv_s("Reins", false, bekannt).as_deref(), Some("Rein"));
        assert_eq!(
            genitiv_s("Kilians", false, bekannt).as_deref(),
            Some("Kilian")
        );
        assert_eq!(genitiv_s("Webers", true, bekannt).as_deref(), Some("Weber"));
        assert_eq!(
            genitiv_s("Webers", false, bekannt),
            None,
            "ohne Bezug und unbekannt"
        );
        for bleibt in [
            "Haas", "Kraus", "Weiß", "Voß", "Fuchs", "Endres", "Hess", "Graus",
        ] {
            assert_eq!(genitiv_s(bleibt, true, |_| true), None, "{bleibt}");
        }
        assert!(hat_besitzbezug("Klaus Reins Haus"));
        assert!(hat_besitzbezug("Claus Reins Töchter"));
        assert!(!hat_besitzbezug("Klaus Reins"));
        assert_eq!(
            genitiv_grund("Reins", "Rein", "Claus Reins Töchter"),
            "Genitiv-s?: Reins → Rein („Claus Reins Töchter“)"
        );
        let g = crate::pruefarten::zerlegen(&genitiv_grund("Reins", "Rein", "Claus Reins Töchter"));
        assert_eq!(g.art, crate::pruefarten::ART_GENITIV);
        assert_eq!(g.detail.as_deref(), Some("Reins → Rein"));
        assert_eq!(g.beispiel.as_deref(), Some("Claus Reins Töchter"));
    }
}
