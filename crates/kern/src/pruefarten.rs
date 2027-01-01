//! Prüfen nach Art: die offenen Prüfgründe nach Art gruppiert, eine Regel für alle Fälle
//! einer Art (oder einer Untergruppe) auf einmal.
//!
//! Die Prüfgründe einer Fundstelle stehen mit „; “ verbunden in `citations.pruefgrund`.
//! Die Art eines Grundes ist sein Text ohne die Einzelheit: „unbekannter Zusatz: Ki.
//! („Killian Graus Ki.“)“ hat die Art „unbekannter Zusatz“, die Einzelheit „Ki.“ und das
//! Beispiel „Killian Graus Ki.“.

use rusqlite::{OptionalExtension, Transaction, params};

use crate::abfragen::QUELLEN_REIHENFOLGE;
use crate::{Fehler, Projekt, Result};

/// Trenner der Prüfgründe in `citations.pruefgrund` (siehe `fundstelle_anlegen`).
pub(crate) const TRENNER: &str = "; ";

/// Art der Gründe, die eine Zeile der Quelle keinem Feld zuordnen konnten.
pub const ART_ZEILE: &str = "Zeile nicht zugeordnet";
/// Art der Gründe, bei denen Vor- und Nachname vermutlich vertauscht sind.
pub const ART_VERTAUSCHT: &str = "Vor- und Nachname vertauscht?";
/// Art der Gründe, bei denen ein Nachname auf -s ein Genitiv sein kann („Klaus Reins Haus“).
pub const ART_GENITIV: &str = "Genitiv-s?";

/// Fundstelle, die eine KI eingetragen hat. Erledigt wird das nur einzeln, mit `als_geprueft`;
/// deshalb passt keine Regel dazu.
pub const ART_KI: &str = "von KI eingetragen";
/// Den letzten offenen Grund hat eine KI erledigt: zählt, aber kein Mensch hat es bestätigt.
pub const ART_KI_ERLEDIGT: &str = "von KI erledigt";

/// Ein Prüfgrund, zerlegt.
#[derive(Debug, Clone, PartialEq)]
pub struct Pruefgrund {
    pub art: String,
    /// Worauf sich der Grund bezieht, etwa der Zusatz, die Zeile oder die Hausnummer.
    pub detail: Option<String>,
    /// Der Name, an dem der Grund auffiel (Teil in „(„…“)“ am Ende).
    pub beispiel: Option<String>,
}

/// Eine Untergruppe einer Art: alle Fälle mit derselben Einzelheit.
#[derive(Debug, Clone, PartialEq)]
pub struct PruefUntergruppe {
    /// `None`: Gründe dieser Art ohne Einzelheit.
    pub detail: Option<String>,
    /// Zahl der Fundstellen.
    pub anzahl: usize,
    /// Bis zu zwei Beispiele (Name aus dem Grund, sonst die Angabe der Fundstelle).
    pub beispiele: Vec<String>,
    /// Die Zuordnungsregel, die auf die Einzelheit passt (nur „Zeile nicht zugeordnet“).
    pub regel: Option<crate::Bedeutung>,
}

/// Alle offenen Prüfgründe einer Art.
#[derive(Debug, Clone, PartialEq)]
pub struct Pruefgruppe {
    pub art: String,
    /// Zahl der Fundstellen.
    pub anzahl: usize,
    /// Nach Anzahl sortiert.
    pub untergruppen: Vec<PruefUntergruppe>,
}

impl Pruefgruppe {
    /// Die Regeln für die Art oder eine Untergruppe; die erste ist der Vorschlag. Trifft eine
    /// Zuordnungsregel (eine der) nicht zugeordneten Zeilen, steht „Regel anwenden“ vorn.
    pub fn regeln(&self, detail: Option<&str>) -> Vec<PruefRegel> {
        let mut liste = PruefRegel::fuer(&self.art).to_vec();
        let trifft = self.untergruppen.iter().any(|u| {
            u.regel.is_some()
                && detail.is_none_or(|d| u.detail.as_deref().map(schluessel) == Some(schluessel(d)))
        });
        if trifft {
            liste.insert(0, PruefRegel::Zuordnung);
        }
        liste
    }
}

/// Eine betroffene Fundstelle.
#[derive(Debug, Clone, PartialEq)]
pub struct PruefFall {
    pub id: i64,
    pub quelle: String,
    pub angabe: String,
    pub haus: Option<String>,
    pub zeilen: Option<(u32, u32)>,
    /// Die passenden Gründe, wie gespeichert (mehrere mit „; “).
    pub grund: String,
    /// Zeile des Originaltexts, auf die sich der Grund bezieht, wenn sie sich finden lässt.
    pub originalzeile: Option<String>,
    /// Zahl der anderen offenen Gründe dieser Fundstelle.
    pub weitere: usize,
}

/// Was mit den Fällen einer Art geschieht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PruefRegel {
    /// Die Deutung des Imports stimmt; nur der Grund wird erledigt.
    DeutungBestaetigen,
    /// Die nicht zugeordnete Zeile an die Bemerkung der Fundstelle anhängen.
    AlsBemerkung,
    /// Vor- und Nachname der genannten Person tauschen.
    Tauschen,
    /// Vor- und Nachname stimmen so.
    Belassen,
    /// Die Zeile nach der passenden Zuordnungsregel deuten („und“: gemeinsame Besitzer,
    /// „abg. 1805“: Bemerkung …).
    Zuordnung,
    /// Das Genitiv-s vom Nachnamen nehmen („Reins“ → „Rein“).
    GenitivEntfernen,
}

impl PruefRegel {
    /// Die Regeln, die zu einer Art passen; die erste ist der Vorschlag.
    pub fn fuer(art: &str) -> &'static [PruefRegel] {
        match art {
            ART_KI | ART_KI_ERLEDIGT => &[],
            ART_ZEILE => &[PruefRegel::AlsBemerkung, PruefRegel::DeutungBestaetigen],
            ART_VERTAUSCHT => &[PruefRegel::Tauschen, PruefRegel::Belassen],
            ART_GENITIV => &[PruefRegel::GenitivEntfernen, PruefRegel::Belassen],
            _ => &[PruefRegel::DeutungBestaetigen],
        }
    }

    /// Passt die Regel zur Art? Wie `fuer`, dazu „Nach Zuordnungsregel“ bei nicht
    /// zugeordneten Zeilen.
    pub fn passt_zu(self, art: &str) -> bool {
        PruefRegel::fuer(art).contains(&self) || (art == ART_ZEILE && self == PruefRegel::Zuordnung)
    }

    /// Ausführlicher Name, so auch im Vermerk der Fundstelle.
    pub fn name(self) -> sprache::Wort {
        match self {
            PruefRegel::DeutungBestaetigen => {
                sprache::Wort::neu("Deutung bestätigen", "Confirm interpretation")
            }
            PruefRegel::AlsBemerkung => {
                sprache::Wort::neu("Zeile als Bemerkung übernehmen", "Take over line as remark")
            }
            PruefRegel::Tauschen => {
                sprache::Wort::neu("Vor- und Nachname tauschen", "Swap first and last name")
            }
            PruefRegel::Belassen => sprache::Wort::neu("Namen belassen", "Leave names"),
            PruefRegel::Zuordnung => sprache::Wort::neu(
                "Nach Zuordnungsregel deuten",
                "Interpret by assignment rule",
            ),
            PruefRegel::GenitivEntfernen => {
                sprache::Wort::neu("Genitiv-s entfernen", "Remove genitive -s")
            }
        }
    }

    /// Kurzer Name für Knöpfe.
    pub fn knopf(self) -> &'static str {
        match self {
            PruefRegel::DeutungBestaetigen => tr!("Deutung bestätigen", "Confirm interpretation"),
            PruefRegel::AlsBemerkung => tr!("Als Bemerkung übernehmen", "Take over as remark"),
            PruefRegel::Tauschen => tr!("Tauschen", "Swap"),
            PruefRegel::Belassen => tr!("Belassen", "Leave"),
            PruefRegel::Zuordnung => tr!("Regel anwenden", "Apply rule"),
            PruefRegel::GenitivEntfernen => tr!("-s entfernen", "Remove -s"),
        }
    }
}

/// Zerlegt einen Prüfgrund in Art, Einzelheit und Beispiel.
///
/// Das Beispiel ist der Teil „(„…“)“ am Ende. Die Einzelheit steht nach dem ersten „: “
/// oder in „…“ mitten im Text („Hausnummer „108 a/b“ nicht erkannt“); die Art ist der Rest.
/// Eine Zeilennummer vorn („Zeile 12: …“ aus dem Tabellen-Import) gehört nicht zur Art.
pub fn zerlegen(grund: &str) -> Pruefgrund {
    let mut text = grund.trim().to_string();
    let mut beispiel = None;
    if text.ends_with("“)")
        && let Some(i) = text.rfind(" („")
    {
        beispiel = Some(text[i + " („".len()..text.len() - "“)".len()].to_string());
        text.truncate(i);
    }
    if let Some(rest) = text.strip_prefix("Zeile ") {
        let ziffern = rest.chars().take_while(char::is_ascii_digit).count();
        let nach = &rest[ziffern..];
        if ziffern > 0 {
            if let Some(r) = nach.strip_prefix(": ") {
                text = r.to_string();
            } else if nach.starts_with(' ') {
                text = format!("Zeile{nach}");
            }
        }
    }
    let (art, detail) = if let Some((kopf, rest)) = text.split_once(": ") {
        (kopf.trim().to_string(), Some(ohne_anfuehrung(rest.trim())))
    } else if let Some(a) = text.find('„').filter(|a| *a > 0)
        && let Some(b) = text[a..].find('“').map(|b| a + b)
    {
        let detail = text[a + '„'.len_utf8()..b].to_string();
        let art = format!("{} {}", &text[..a], &text[b + '“'.len_utf8()..]);
        (
            art.split_whitespace().collect::<Vec<_>>().join(" "),
            Some(detail),
        )
    } else {
        (text.clone(), None)
    };
    Pruefgrund {
        art,
        detail: detail.filter(|d| !d.trim().is_empty()),
        beispiel,
    }
}

fn ohne_anfuehrung(s: &str) -> String {
    s.strip_prefix('„')
        .and_then(|r| r.strip_suffix('“'))
        .unwrap_or(s)
        .to_string()
}

/// Vergleichsschlüssel einer Einzelheit: Groß-/Kleinschreibung und Leerraum zählen nicht.
fn schluessel(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Gehört der Grund zur Art und (wenn angegeben) zur Einzelheit?
fn passt(g: &Pruefgrund, art: &str, detail: Option<&str>) -> bool {
    g.art == art
        && detail.is_none_or(|d| g.detail.as_deref().map(schluessel) == Some(schluessel(d)))
}

/// Eine offene Fundstelle mit ihren Gründen.
pub(crate) struct Offen {
    pub(crate) id: i64,
    pub(crate) quelle: String,
    pub(crate) angabe: String,
    pub(crate) haus: Option<String>,
    pub(crate) zeilen: Option<(u32, u32)>,
    pub(crate) gruende: Vec<String>,
    pub(crate) original: Option<String>,
}

impl Projekt {
    /// Fundstellen mit Status „pruefen“ in der Reihenfolge der Prüfliste.
    pub(crate) fn offene(&self, quelle: Option<i64>) -> Result<Vec<Offen>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT c.id, s.titel, c.angabe, h.hausnummer, c.zeilen_von, c.zeilen_bis, \
             coalesce(c.pruefgrund, ''), c.originaltext FROM citations c \
             JOIN sources s ON s.id = c.source_id LEFT JOIN houses h ON h.id = c.haus_id \
             WHERE c.status = 'pruefen' AND c.id NOT IN (SELECT id FROM lesepult_fundstellen) \
             AND (?1 IS NULL OR c.source_id = ?1) \
             ORDER BY {QUELLEN_REIHENFOLGE}, c.zeilen_von, c.id"
        ))?;
        let liste = stmt
            .query_map([quelle], |r| {
                let von: Option<u32> = r.get(4)?;
                let bis: Option<u32> = r.get(5)?;
                let grund: String = r.get(6)?;
                Ok(Offen {
                    id: r.get(0)?,
                    quelle: r.get(1)?,
                    angabe: r.get(2)?,
                    haus: r.get(3)?,
                    zeilen: von.zip(bis),
                    gruende: grund
                        .split(TRENNER)
                        .filter(|g| !g.trim().is_empty())
                        .map(str::to_string)
                        .collect(),
                    original: r.get(7)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(liste)
    }

    /// Die offenen Prüfgründe nach Art, mit Untergruppen je Einzelheit; nach Anzahl sortiert.
    pub fn pruefgruppen(&self, quelle: Option<i64>) -> Result<Vec<Pruefgruppe>> {
        let regeln = self.zuordnungsregeln()?;
        // Art → (Fundstellen, Untergruppen: Schlüssel → Untergruppe)
        let mut arten: Vec<(Pruefgruppe, Vec<Option<String>>)> = Vec::new();
        for f in self.offene(quelle)? {
            let mut gezaehlt: Vec<(String, Option<String>)> = Vec::new();
            for g in f.gruende.iter().map(|g| zerlegen(g)) {
                let key = g.detail.as_deref().map(schluessel);
                let neu_art = !gezaehlt.iter().any(|(a, _)| *a == g.art);
                let neu_unter = !gezaehlt.iter().any(|(a, k)| *a == g.art && *k == key);
                gezaehlt.push((g.art.clone(), key.clone()));
                let i = match arten.iter().position(|(x, _)| x.art == g.art) {
                    Some(i) => i,
                    None => {
                        arten.push((
                            Pruefgruppe {
                                art: g.art.clone(),
                                anzahl: 0,
                                untergruppen: Vec::new(),
                            },
                            Vec::new(),
                        ));
                        arten.len() - 1
                    }
                };
                let (gruppe, schluessel_) = &mut arten[i];
                if neu_art {
                    gruppe.anzahl += 1;
                }
                let j = match schluessel_.iter().position(|k| *k == key) {
                    Some(j) => j,
                    None => {
                        schluessel_.push(key);
                        let regel = (g.art == ART_ZEILE)
                            .then(|| g.detail.as_deref().and_then(|d| regeln.zeile(d)))
                            .flatten()
                            .map(|t| t.regel.bedeutung);
                        gruppe.untergruppen.push(PruefUntergruppe {
                            detail: g.detail.clone(),
                            anzahl: 0,
                            beispiele: Vec::new(),
                            regel,
                        });
                        gruppe.untergruppen.len() - 1
                    }
                };
                let u = &mut gruppe.untergruppen[j];
                if neu_unter {
                    u.anzahl += 1;
                }
                let beispiel = g.beispiel.unwrap_or_else(|| f.angabe.clone());
                if u.beispiele.len() < 2 && !u.beispiele.contains(&beispiel) {
                    u.beispiele.push(beispiel);
                }
            }
        }
        let mut gruppen: Vec<Pruefgruppe> = arten.into_iter().map(|(g, _)| g).collect();
        for g in &mut gruppen {
            g.untergruppen.sort_by(|a, b| {
                b.anzahl.cmp(&a.anzahl).then_with(|| {
                    let k = |u: &PruefUntergruppe| u.detail.as_deref().map(schluessel);
                    k(a).cmp(&k(b))
                })
            });
        }
        gruppen.sort_by(|a, b| {
            b.anzahl
                .cmp(&a.anzahl)
                .then_with(|| a.art.to_lowercase().cmp(&b.art.to_lowercase()))
        });
        Ok(gruppen)
    }

    /// Die Regeln, die zu einer Art (und Untergruppe) passen; die erste ist der Vorschlag.
    /// Trifft eine Zuordnungsregel die nicht zugeordnete Zeile, steht sie vorn.
    pub fn pruefregeln(&self, art: &str, detail: Option<&str>) -> Result<Vec<PruefRegel>> {
        let mut liste = PruefRegel::fuer(art).to_vec();
        if art == ART_ZEILE {
            let regeln = self.zuordnungsregeln()?;
            let trifft = match detail {
                Some(d) => regeln.zeile(d).is_some(),
                None => self.offene(None)?.iter().any(|f| {
                    f.gruende.iter().map(|g| zerlegen(g)).any(|g| {
                        g.art == ART_ZEILE && g.detail.is_some_and(|d| regeln.zeile(&d).is_some())
                    })
                }),
            };
            if trifft {
                liste.insert(0, PruefRegel::Zuordnung);
            }
        }
        Ok(liste)
    }

    /// Die offenen Fundstellen mit einem Grund dieser Art (und Einzelheit, wenn angegeben).
    pub fn pruef_faelle(
        &self,
        art: &str,
        detail: Option<&str>,
        quelle: Option<i64>,
    ) -> Result<Vec<PruefFall>> {
        let mut faelle = Vec::new();
        for f in self.offene(quelle)? {
            let treffer: Vec<(&String, Pruefgrund)> = f
                .gruende
                .iter()
                .map(|g| (g, zerlegen(g)))
                .filter(|(_, z)| passt(z, art, detail))
                .collect();
            let Some((_, erster)) = treffer.first() else {
                continue;
            };
            // genauer Bezug zuerst: der Name, dann die Einzelheit
            let originalzeile = [erster.beispiel.as_deref(), erster.detail.as_deref()]
                .into_iter()
                .flatten()
                .find_map(|bezug| {
                    f.original
                        .as_deref()?
                        .split('\n')
                        .find(|z| z.contains(bezug))
                        .map(str::to_string)
                });
            faelle.push(PruefFall {
                id: f.id,
                quelle: f.quelle,
                angabe: f.angabe,
                haus: f.haus,
                zeilen: f.zeilen,
                grund: treffer
                    .iter()
                    .map(|(g, _)| g.as_str())
                    .collect::<Vec<_>>()
                    .join(TRENNER),
                originalzeile,
                weitere: f.gruende.len() - treffer.len(),
            });
        }
        Ok(faelle)
    }

    /// Erledigt die Gründe dieser Art (und Einzelheit) in den Fundstellen nach der Regel.
    /// Die übrigen Gründe bleiben; ist keiner mehr offen, wird die Fundstelle „ok“. Die
    /// Entscheidung steht danach in den Notizen der Fundstelle. Gibt die Zahl der
    /// Fundstellen zurück, in denen ein Grund erledigt wurde.
    pub fn pruefgrund_erledigen(
        &mut self,
        fundstellen: &[i64],
        art: &str,
        detail: Option<&str>,
        regel: PruefRegel,
    ) -> Result<usize> {
        if !regel.passt_zu(art) {
            return Err(Fehler::Ungueltig(trf!(
                "Die Regel „{}“ passt nicht zu „{art}“.",
                "The rule “{}” does not fit “{art}”.",
                regel.name()
            )));
        }
        let regeln = self.zuordnungsregeln()?;
        self.transaktion(|s| {
            let mut erledigt = 0;
            for &id in fundstellen {
                if erledigen_in(&s.tx, id, art, detail, regel, &regeln, false)? {
                    erledigt += 1;
                }
            }
            Ok(erledigt)
        })
    }
}

/// Erledigt in einer Fundstelle die Gründe dieser Art (und Einzelheit) nach der Regel.
/// `true`, wenn mindestens ein Grund erledigt wurde.
#[allow(clippy::too_many_arguments)]
pub(crate) fn erledigen_in(
    tx: &Transaction<'_>,
    id: i64,
    art: &str,
    detail: Option<&str>,
    regel: PruefRegel,
    regeln: &crate::Zuordnungsregeln,
    von_ki: bool,
) -> Result<bool> {
    let zeile: Option<(Option<String>, Option<String>, Option<String>)> = tx
        .query_row(
            "SELECT pruefgrund, bemerkung, notizen FROM citations WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((Some(grund), bemerkung, notizen)) = zeile else {
        return Ok(false);
    };
    let nicht_leer = |t: &String| !t.trim().is_empty();
    let mut bemerkungen: Vec<String> = bemerkung.filter(nicht_leer).into_iter().collect();
    let (mut bleiben, mut fertig) = (Vec::new(), Vec::new());
    for g in grund.split(TRENNER).filter(|g| !g.trim().is_empty()) {
        let z = zerlegen(g);
        if !passt(&z, art, detail) {
            bleiben.push(g);
            continue;
        }
        let geschafft = match regel {
            PruefRegel::AlsBemerkung => {
                bemerkungen.extend(z.detail);
                true
            }
            PruefRegel::Tauschen => namen_tauschen(tx, id, z.beispiel.as_deref())?,
            PruefRegel::GenitivEntfernen => genitiv_entfernen(tx, id, &z)?,
            PruefRegel::Zuordnung => {
                use crate::regeln::Wirkung;
                match z.detail.as_deref() {
                    Some(d) => match crate::regeln::regel_anwenden(tx, id, d, regeln)? {
                        Wirkung::Keine => false,
                        Wirkung::Erledigt => true,
                        Wirkung::Bemerkung(b) => {
                            if !bemerkungen.contains(&b) {
                                bemerkungen.push(b);
                            }
                            true
                        }
                    },
                    None => false,
                }
            }
            PruefRegel::DeutungBestaetigen | PruefRegel::Belassen => true,
        };
        if geschafft {
            fertig.push(g);
        } else {
            bleiben.push(g);
        }
    }
    if fertig.is_empty() {
        return Ok(false);
    }
    let mut vermerk: Vec<String> = notizen.filter(nicht_leer).into_iter().collect();
    vermerk.extend(fertig.iter().map(|g| {
        let wer = if von_ki { ART_KI_ERLEDIGT } else { "geprüft" };
        format!("{wer} nach Regel: {} ({g})", regel.name().de)
    }));
    if von_ki && bleiben.is_empty() {
        bleiben.push(ART_KI_ERLEDIGT);
    }
    let rest = (!bleiben.is_empty()).then(|| bleiben.join(TRENNER));
    tx.execute(
        "UPDATE citations SET pruefgrund = ?1, \
         status = CASE WHEN ?1 IS NULL THEN 'ok' ELSE status END, \
         bemerkung = ?2, notizen = ?3 WHERE id = ?4",
        params![
            rest,
            (!bemerkungen.is_empty()).then(|| bemerkungen.join("; ")),
            vermerk.join("\n"),
            id
        ],
    )?;
    Ok(true)
}

/// Nimmt das Genitiv-s vom Nachnamen der Person, an deren Nennung der Grund auffiel.
/// Die Einzelheit lautet „Reins → Rein“. `false`, wenn sich die Person nicht finden lässt.
fn genitiv_entfernen(tx: &Transaction<'_>, fundstelle: i64, g: &Pruefgrund) -> Result<bool> {
    let Some((von, nach)) = g.detail.as_deref().and_then(|d| d.split_once(" → ")) else {
        return Ok(false);
    };
    let mut stmt = tx.prepare(
        "SELECT p.id, p.nachname, coalesce(e.name_original, '') \
         FROM event_citations ec JOIN events e ON e.id = ec.event_id \
         JOIN persons p ON p.id = e.person_id WHERE ec.citation_id = ?1 \
         ORDER BY e.reihenfolge, e.id",
    )?;
    let personen: Vec<(i64, String, String)> = stmt
        .query_map([fundstelle], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let passt = |p: &&(i64, String, String)| {
        g.beispiel
            .as_deref()
            .is_none_or(|b| p.2.starts_with(b) || b.starts_with(&p.2))
    };
    let Some((person, nachname, _)) = personen
        .iter()
        .filter(passt)
        .find(|p| p.1 == von || p.1 == nach)
    else {
        return Ok(false);
    };
    if nachname == von {
        tx.execute(
            "UPDATE persons SET nachname = ?1 WHERE id = ?2",
            params![nach, person],
        )?;
    }
    Ok(true)
}

/// Tauscht Vor- und Nachnamen der Person, an deren Nennung der Grund auffiel (`beispiel`
/// ist der Name im Original). Ist schon getauscht oder anders berichtigt, bleibt der Name.
/// `false`, wenn sich die Person nicht finden lässt.
fn namen_tauschen(tx: &Transaction<'_>, fundstelle: i64, beispiel: Option<&str>) -> Result<bool> {
    let Some(b) = beispiel else {
        return Ok(false);
    };
    let mit_rest =
        |ganz: &str, anfang: &str| ganz == anfang || ganz.starts_with(&format!("{anfang} "));
    let mut stmt = tx.prepare(
        "SELECT p.id, p.vorname, p.nachname, coalesce(e.name_original, '') \
         FROM event_citations ec JOIN events e ON e.id = ec.event_id \
         JOIN persons p ON p.id = e.person_id WHERE ec.citation_id = ?1 \
         ORDER BY e.reihenfolge, e.id",
    )?;
    let personen: Vec<(i64, String, String, String)> = stmt
        .query_map([fundstelle], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let Some((person, vor, nach, _)) = personen.into_iter().find(|p| mit_rest(&p.3, b)) else {
        return Ok(false);
    };
    if vor.trim().is_empty() {
        return Ok(false);
    }
    if mit_rest(b, &format!("{vor} {nach}")) {
        tx.execute(
            "UPDATE persons SET vorname = ?1, nachname = ?2 WHERE id = ?3",
            params![nach, vor, person],
        )?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::*;

    fn grund(art: &str, detail: Option<&str>, beispiel: Option<&str>) -> Pruefgrund {
        Pruefgrund {
            art: art.into(),
            detail: detail.map(String::from),
            beispiel: beispiel.map(String::from),
        }
    }

    #[test]
    fn gruende_zerlegen() {
        let faelle = [
            (
                "unbekannter Zusatz: Ki. („Killian Graus Ki.“)",
                grund("unbekannter Zusatz", Some("Ki."), Some("Killian Graus Ki.")),
            ),
            (
                "Zeile nicht zugeordnet: Armen Haus genannt",
                grund("Zeile nicht zugeordnet", Some("Armen Haus genannt"), None),
            ),
            (
                "Zeile nicht zugeordnet: NB.: dies Wohnhaus hat er als",
                grund(
                    "Zeile nicht zugeordnet",
                    Some("NB.: dies Wohnhaus hat er als"),
                    None,
                ),
            ),
            (
                "Hausnummer „108 a/b“ nicht erkannt",
                grund("Hausnummer nicht erkannt", Some("108 a/b"), None),
            ),
            (
                "Hausnummer unvollständig: „147/“",
                grund("Hausnummer unvollständig", Some("147/"), None),
            ),
            (
                "Hausnummer außer der Reihe",
                grund("Hausnummer außer der Reihe", None, None),
            ),
            (
                "Witwe ohne Nachnamen, Nachname vom Vorgänger übernommen („Wittib Barbara“)",
                grund(
                    "Witwe ohne Nachnamen, Nachname vom Vorgänger übernommen",
                    None,
                    Some("Wittib Barbara"),
                ),
            ),
            (
                "Vor- und Nachname vertauscht? („Matthes Fridrich“)",
                grund(ART_VERTAUSCHT, None, Some("Matthes Fridrich")),
            ),
            (
                "„wie oben“ ohne Bezug",
                grund("„wie oben“ ohne Bezug", None, None),
            ),
            (
                "Wert unklar: 100 fl.",
                grund("Wert unklar", Some("100 fl."), None),
            ),
            // Tabellen-Import: Zeilennummer vorn gehört nicht zur Art
            (
                "Zeile 12: Jahr „1x“ nicht erkannt",
                grund("Jahr nicht erkannt", Some("1x"), None),
            ),
            (
                "Zeile 7: Datum „Ostern“ ohne eindeutiges Jahr",
                grund("Datum ohne eindeutiges Jahr", Some("Ostern"), None),
            ),
            (
                "Zeile 3 ohne Namen: „Schmied“",
                grund("Zeile ohne Namen", Some("Schmied"), None),
            ),
        ];
        for (text, erwartet) in faelle {
            assert_eq!(zerlegen(text), erwartet, "{text}");
        }
    }

    struct Fixture {
        _dir: tempfile::TempDir,
        p: Projekt,
        q1: QuelleId,
        q2: QuelleId,
        /// Fundstellen in der Reihenfolge des Anlegens.
        f: Vec<i64>,
    }

    /// Quelle A: Zeilen nicht zugeordnet, Hausnummern; Quelle B: Zusätze, vertauschte Namen.
    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let mut p = Projekt::neu(&dir.path().join("p.hausgeschichte")).unwrap();
        let (q1, q2, f) = p
            .transaktion(|s| {
                let q1 = s.quelle_anlegen(&NeueQuelle {
                    titel: "Quelle A".into(),
                    von: Some(1796),
                    ..Default::default()
                })?;
                let q2 = s.quelle_anlegen(&NeueQuelle {
                    titel: "Quelle B".into(),
                    von: Some(1817),
                    ..Default::default()
                })?;
                let mut ids = Vec::new();
                let mut fund = |q: QuelleId,
                                nr: Option<&str>,
                                gruende: &[&str],
                                original: &str,
                                bemerkung: Option<&str>,
                                namen: &[(&str, &str, &str)]|
                 -> Result<()> {
                    let h = nr.map(|n| s.haus(n)).transpose()?;
                    let f = s.fundstelle_anlegen(&NeueFundstelle {
                        quelle: q,
                        haus: h,
                        angabe: format!("Nr. {}", nr.unwrap_or("?")),
                        originaltext: Some(original.into()),
                        zeilen: Some((1, 2)),
                        pruefgruende: gruende.iter().map(|g| g.to_string()).collect(),
                        lage: None,
                        bemerkung: bemerkung.map(String::from),
                    })?;
                    ids.push(f.0);
                    for (i, (vor, nach, original)) in namen.iter().enumerate() {
                        let person = s.person_im_haus(
                            h.unwrap(),
                            &NeuePerson {
                                vorname: (*vor).into(),
                                nachname: (*nach).into(),
                                ..Default::default()
                            },
                        )?;
                        s.ereignis_anlegen(
                            &NeuesEreignis {
                                person,
                                haus: h,
                                typ: "Besitzer".into(),
                                jahr: None,
                                datum_text: None,
                                datum: None,
                                reihenfolge: Some(i as u32 + 1),
                                name_original: Some((*original).into()),
                                beruf: None,
                                zusatz: None,
                                notizen: None,
                                folge: None,
                            },
                            f,
                        )?;
                    }
                    Ok(())
                };
                fund(
                    q1,
                    Some("1"),
                    &[
                        "Zeile nicht zugeordnet: Armen Haus genannt",
                        "Hausnummer außer der Reihe",
                    ],
                    "1\tHans Weber\n\tArmen Haus genannt",
                    Some("Datum ohne Namen: 1800"),
                    &[],
                )?;
                fund(
                    q1,
                    Some("2"),
                    &["Zeile nicht zugeordnet: armen  Haus genannt"],
                    "2\tJörg Weber\n\tarmen  Haus genannt",
                    None,
                    &[],
                )?;
                fund(
                    q1,
                    Some("3"),
                    &["Zeile nicht zugeordnet: und"],
                    "3\tAdam Rein\n\tund",
                    None,
                    &[],
                )?;
                fund(
                    q2,
                    Some("4"),
                    &["unbekannter Zusatz: Ki. („Killian Graus Ki.“)"],
                    "4\tKillian Graus Ki.",
                    None,
                    &[("Killian", "Graus", "Killian Graus Ki.")],
                )?;
                fund(
                    q2,
                    Some("5"),
                    &[
                        "unbekannter Zusatz: Ki. („Hans Graus Ki.“)",
                        "Vor- und Nachname vertauscht? („Matthes Fridrich“)",
                    ],
                    "5\tHans Graus Ki.\n\tMatthes Fridrich",
                    None,
                    &[
                        ("Hans", "Graus", "Hans Graus Ki."),
                        ("Matthes", "Fridrich", "Matthes Fridrich"),
                    ],
                )?;
                fund(
                    q2,
                    Some("6"),
                    &["unbekannter Zusatz: jun. („Georg Bauer jun.“)"],
                    "6\tGeorg Bauer jun.",
                    None,
                    &[("Georg", "Bauer", "Georg Bauer jun.")],
                )?;
                fund(
                    q1,
                    Some("7"),
                    &["Hausnummer „108 a/b“ nicht erkannt"],
                    "108 a/b\tPeter Hock",
                    None,
                    &[],
                )?;
                fund(
                    q1,
                    None,
                    &["Hausnummer unvollständig: „147/“"],
                    "147/\tMichel Kraus",
                    None,
                    &[],
                )?;
                fund(q1, Some("9"), &[], "9\tAndreas Rein", None, &[])?;
                Ok((q1, q2, ids))
            })
            .unwrap();
        Fixture {
            _dir: dir,
            p,
            q1,
            q2,
            f,
        }
    }

    fn feld(p: &Projekt, id: i64, spalte: &str) -> Option<String> {
        p.conn
            .query_row(
                &format!("SELECT {spalte} FROM citations WHERE id = ?1"),
                [id],
                |r| r.get(0),
            )
            .unwrap()
    }

    fn kurz(g: &[Pruefgruppe]) -> Vec<(&str, usize)> {
        g.iter().map(|g| (g.art.as_str(), g.anzahl)).collect()
    }

    #[test]
    fn gruppen_nach_art_und_einzelheit() {
        let x = fixture();
        let g = x.p.pruefgruppen(None).unwrap();
        assert_eq!(
            kurz(&g),
            [
                ("unbekannter Zusatz", 3),
                ("Zeile nicht zugeordnet", 3),
                ("Hausnummer außer der Reihe", 1),
                ("Hausnummer nicht erkannt", 1),
                ("Hausnummer unvollständig", 1),
                (ART_VERTAUSCHT, 1),
            ]
        );
        let zusatz = &g[0].untergruppen;
        assert_eq!(zusatz.len(), 2);
        assert_eq!(zusatz[0].detail.as_deref(), Some("Ki."));
        assert_eq!(zusatz[0].anzahl, 2);
        assert_eq!(zusatz[0].beispiele, ["Killian Graus Ki.", "Hans Graus Ki."]);
        // gleiche Zeile, anders geschrieben: eine Untergruppe
        let zeile = &g[1].untergruppen;
        assert_eq!(zeile[0].detail.as_deref(), Some("Armen Haus genannt"));
        assert_eq!(zeile[0].anzahl, 2);
        assert_eq!(zeile[1].detail.as_deref(), Some("und"));
        assert_eq!(g[5].untergruppen[0].detail, None);
        assert_eq!(g[5].untergruppen[0].beispiele, ["Matthes Fridrich"]);

        let nur_b = x.p.pruefgruppen(Some(x.q2.0)).unwrap();
        assert_eq!(
            kurz(&nur_b),
            [("unbekannter Zusatz", 3), (ART_VERTAUSCHT, 1)]
        );
        assert_eq!(
            kurz(&x.p.pruefgruppen(Some(x.q1.0)).unwrap())[0],
            ("Zeile nicht zugeordnet", 3)
        );
    }

    #[test]
    fn faelle_einer_untergruppe() {
        let x = fixture();
        let f =
            x.p.pruef_faelle("unbekannter Zusatz", Some("Ki."), None)
                .unwrap();
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].id, x.f[3]);
        assert_eq!(f[0].quelle, "Quelle B");
        assert_eq!(f[0].haus.as_deref(), Some("4"));
        assert_eq!(f[0].grund, "unbekannter Zusatz: Ki. („Killian Graus Ki.“)");
        assert_eq!(f[0].originalzeile.as_deref(), Some("4\tKillian Graus Ki."));
        assert_eq!(f[0].weitere, 0);
        assert_eq!(f[1].weitere, 1);
        let alle = x.p.pruef_faelle("unbekannter Zusatz", None, None).unwrap();
        assert_eq!(alle.len(), 3);
        let zeile =
            x.p.pruef_faelle(ART_ZEILE, Some("ARMEN HAUS GENANNT"), None)
                .unwrap();
        assert_eq!(zeile.len(), 2);
        assert_eq!(
            zeile[0].originalzeile.as_deref(),
            Some("\tArmen Haus genannt")
        );
        assert_eq!(zeile[0].weitere, 1);
        assert!(
            x.p.pruef_faelle(ART_ZEILE, None, Some(x.q2.0))
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn deutung_bestaetigen_erledigt_nur_diesen_grund() {
        let mut x = fixture();
        let ids: Vec<i64> =
            x.p.pruef_faelle("unbekannter Zusatz", Some("Ki."), None)
                .unwrap()
                .iter()
                .map(|f| f.id)
                .collect();
        let n =
            x.p.pruefgrund_erledigen(
                &ids,
                "unbekannter Zusatz",
                Some("Ki."),
                PruefRegel::DeutungBestaetigen,
            )
            .unwrap();
        assert_eq!(n, 2);
        // Fundstelle 4 hat keinen Grund mehr: ok
        let f4 = x.p.fundstelle(x.f[3]).unwrap().unwrap();
        assert!(!f4.status_pruefen);
        assert!(f4.pruefgruende.is_empty());
        assert_eq!(
            feld(&x.p, x.f[3], "notizen").as_deref(),
            Some(
                "geprüft nach Regel: Deutung bestätigen (unbekannter Zusatz: Ki. („Killian Graus Ki.“))"
            )
        );
        // Fundstelle 5 bleibt mit dem anderen Grund zu prüfen
        let f5 = x.p.fundstelle(x.f[4]).unwrap().unwrap();
        assert!(f5.status_pruefen);
        assert_eq!(
            f5.pruefgruende,
            ["Vor- und Nachname vertauscht? („Matthes Fridrich“)"]
        );
        let g = x.p.pruefgruppen(None).unwrap();
        assert_eq!(g[0].art, "Zeile nicht zugeordnet");
        let zusatz = g.iter().find(|g| g.art == "unbekannter Zusatz").unwrap();
        assert_eq!(zusatz.anzahl, 1);
        // nochmals: nichts mehr zu tun
        let n =
            x.p.pruefgrund_erledigen(
                &ids,
                "unbekannter Zusatz",
                Some("Ki."),
                PruefRegel::DeutungBestaetigen,
            )
            .unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn zeile_als_bemerkung_uebernehmen() {
        let mut x = fixture();
        let ids = [x.f[0], x.f[1], x.f[2]];
        let n =
            x.p.pruefgrund_erledigen(
                &ids,
                ART_ZEILE,
                Some("Armen Haus genannt"),
                PruefRegel::AlsBemerkung,
            )
            .unwrap();
        assert_eq!(n, 2);
        assert_eq!(
            feld(&x.p, x.f[0], "bemerkung").as_deref(),
            Some("Datum ohne Namen: 1800; Armen Haus genannt")
        );
        assert_eq!(
            feld(&x.p, x.f[1], "bemerkung").as_deref(),
            Some("armen  Haus genannt")
        );
        let f1 = x.p.fundstelle(x.f[0]).unwrap().unwrap();
        assert!(f1.status_pruefen);
        assert_eq!(f1.pruefgruende, ["Hausnummer außer der Reihe"]);
        assert!(!x.p.fundstelle(x.f[1]).unwrap().unwrap().status_pruefen);
        // „und“ war nicht gemeint
        assert!(x.p.fundstelle(x.f[2]).unwrap().unwrap().status_pruefen);
        assert_eq!(feld(&x.p, x.f[2], "bemerkung"), None);
    }

    #[test]
    fn namen_tauschen_und_belassen() {
        let mut x = fixture();
        let n =
            x.p.pruefgrund_erledigen(&[x.f[4]], ART_VERTAUSCHT, None, PruefRegel::Tauschen)
                .unwrap();
        assert_eq!(n, 1);
        let f5 = x.p.fundstelle(x.f[4]).unwrap().unwrap();
        let namen: Vec<String> = f5.nennungen.iter().map(|n| n.name()).collect();
        assert_eq!(namen, ["Hans Graus", "Fridrich Matthes"]);
        assert_eq!(
            f5.pruefgruende,
            ["unbekannter Zusatz: Ki. („Hans Graus Ki.“)"]
        );
        assert!(
            feld(&x.p, x.f[4], "notizen")
                .unwrap()
                .starts_with("geprüft nach Regel: Vor- und Nachname tauschen")
        );

        // ein zweiter Fall derselben Person tauscht nicht zurück
        let mut y = fixture();
        let person = y.p.fundstelle(y.f[4]).unwrap().unwrap().nennungen[1].person_id;
        y.p.person_umbenennen(person, "Fridrich", "Matthes")
            .unwrap();
        assert_eq!(
            y.p.pruefgrund_erledigen(&[y.f[4]], ART_VERTAUSCHT, None, PruefRegel::Tauschen)
                .unwrap(),
            1
        );
        assert_eq!(
            y.p.fundstelle(y.f[4]).unwrap().unwrap().nennungen[1].name(),
            "Fridrich Matthes"
        );

        let mut z = fixture();
        z.p.pruefgrund_erledigen(&[z.f[4]], ART_VERTAUSCHT, None, PruefRegel::Belassen)
            .unwrap();
        let f5 = z.p.fundstelle(z.f[4]).unwrap().unwrap();
        assert_eq!(f5.nennungen[1].name(), "Matthes Fridrich");
        assert_eq!(f5.pruefgruende.len(), 1);
    }

    #[test]
    fn unpassende_regel_abgelehnt() {
        let mut x = fixture();
        let r = x.p.pruefgrund_erledigen(
            &[x.f[3]],
            "unbekannter Zusatz",
            None,
            PruefRegel::AlsBemerkung,
        );
        assert!(matches!(r, Err(Fehler::Ungueltig(_))));
        assert!(x.p.fundstelle(x.f[3]).unwrap().unwrap().status_pruefen);
    }
}
