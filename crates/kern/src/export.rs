//! Export als Datei im Format „hausgeschichte/1“ für die Website.
//! Beschreibung der Felder: `docs/export-format.md`.

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::abfragen::QUELLEN_REIHENFOLGE;
use crate::ansicht::PRUEFSTAND;
use crate::datum::jahr_aus;
use crate::folge::{Besitzer, ereignisse_daneben, stufen};
use crate::pruefarten::TRENNER;
use crate::{Projekt, Pruefstand, Result};

pub const FORMAT: &str = "hausgeschichte/1";

#[derive(Debug, Serialize)]
pub struct Export {
    pub format: String,
    pub erzeugt: String,
    pub quellen: Vec<ExportQuelle>,
    pub zaehlungen: Vec<ExportZaehlung>,
    pub haeuser: Vec<ExportHaus>,
    pub zuordnungen: Vec<ExportZuordnung>,
    pub personen: Vec<ExportPersonEintrag>,
    pub plaene: Vec<ExportPlan>,
}

/// Eine Hausnummerierung des Ortes.
#[derive(Debug, Serialize, PartialEq)]
pub struct ExportZaehlung {
    pub name: String,
    pub von: Option<i32>,
    pub bis: Option<i32>,
}

/// Verweis auf ein Haus: Nummer in einer Zählung.
#[derive(Debug, Clone, Serialize, PartialEq, Eq, Hash)]
pub struct HausVerweis {
    pub zaehlung: String,
    pub nr: String,
}

/// Dasselbe Haus in zwei Zählungen, früher → später.
#[derive(Debug, Serialize, PartialEq)]
pub struct ExportZuordnung {
    pub alt: HausVerweis,
    pub neu: HausVerweis,
    pub status: String,
    pub begruendung: Option<String>,
}

/// Eine Person über alle ihre Nennungen.
#[derive(Debug, Serialize, PartialEq)]
pub struct ExportPersonEintrag {
    pub id: String,
    pub name: String,
    pub vorname: String,
    pub nachname: String,
    pub berufe: Vec<String>,
    pub vater: Option<String>,
    pub soehne: Vec<String>,
}

/// Eine Stufe der Besitzerfolge: gemeinsam genannte Besitzer.
#[derive(Debug, Serialize, PartialEq)]
pub struct ExportStufe {
    pub nachfolger: bool,
    pub besitzer: Vec<ExportBesitzer>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct ExportBesitzer {
    pub name: String,
    pub person_ids: Vec<String>,
    pub berufe: Vec<String>,
    pub ab: Option<i32>,
    pub bis: Option<i32>,
    pub genannt: Option<[i32; 2]>,
    pub zeitraum_quellen: Option<[i32; 2]>,
    /// Mindestens ein Beleg ist nicht unsicher.
    pub gesichert: bool,
    pub belege: Vec<ExportBeleg>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct ExportBeleg {
    pub quelle: String,
    pub angabe: String,
    pub rolle: String,
    pub jahr: Option<i32>,
    pub name_original: Option<String>,
    /// Die Fundstelle steht bei einem anderen Haus (sicher zugeordnet, andere Zählung).
    pub als: Option<HausVerweis>,
    /// Von einer KI eingetragen und noch von keinem Menschen bestätigt.
    pub ki_offen: bool,
    /// Noch unsicher, gleich ob KI oder Mensch: zählt erst nach dem Prüfen.
    pub unsicher: bool,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct ExportPlan {
    pub name: String,
    pub zaehlung: String,
    pub jahr: Option<i32>,
    pub von: Option<i32>,
    pub bis: Option<i32>,
    pub herkunft: Option<String>,
    pub rahmen: [f64; 4],
    pub flaechen: Vec<ExportFlaeche>,
    pub beschriftungen: Vec<ExportBeschriftung>,
    pub zeichnungen: Vec<ExportZeichnung>,
}

/// Ein in der App gezeichnetes Grundstück oder eine Straße.
#[derive(Debug, Serialize, PartialEq)]
pub struct ExportZeichnung {
    /// `grundstueck` oder `strasse`
    pub art: String,
    pub name: Option<String>,
    /// Hausnummern in der Zählung des Plans
    pub haeuser: Vec<String>,
    /// Ecken des Grundstücks oder Mittellinie der Straße
    pub punkte: Vec<[f64; 2]>,
    /// Breite der Straße an jedem Punkt
    pub breiten: Vec<f64>,
    pub von: Option<i32>,
    pub bis: Option<i32>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct ExportFlaeche {
    pub art: String,
    pub pfad: String,
    pub nr: Option<String>,
    pub beschriftung: Option<String>,
    pub name: Option<String>,
    pub text: Option<[f64; 2]>,
    pub von: Option<i32>,
    pub bis: Option<i32>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct ExportBeschriftung {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub groesse: f64,
    pub winkel: f64,
}

#[derive(Debug, Serialize)]
pub struct ExportQuelle {
    pub id: String,
    pub titel: String,
    pub signatur: Option<String>,
    pub archiv: Option<String>,
    pub von: Option<i32>,
    pub bis: Option<i32>,
    pub bearbeitung: Option<String>,
    pub typ: Option<String>,
    pub abschrift_von: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ExportHaus {
    pub nr: String,
    pub sort: f64,
    pub zaehlung: String,
    pub fundstellen: Vec<ExportFundstelle>,
    pub besitzerfolge: Vec<ExportStufe>,
}

#[derive(Debug, Serialize)]
pub struct ExportFundstelle {
    pub quelle: String,
    pub angabe: String,
    pub zeilen: Option<[u32; 2]>,
    pub status: String,
    pub pruefgrund: Vec<String>,
    /// Von einer KI eingetragen; mit `status` „pruefen“ noch unbestätigt.
    pub von_ki: bool,
    /// Siehe [`ExportBeleg::unsicher`].
    pub unsicher: bool,
    pub original: Vec<String>,
    pub lage: Option<String>,
    pub bemerkung: Option<String>,
    pub personen: Vec<ExportPerson>,
    pub gebaeude: Vec<ExportGebaeude>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct ExportPerson {
    pub person_id: String,
    pub name: String,
    pub original: Option<String>,
    pub zusatz: Option<String>,
    pub beruf: Option<String>,
    pub rolle: String,
    pub reihenfolge: Option<u32>,
    pub datum_text: Option<String>,
    pub jahr: Option<i32>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ExportGebaeude {
    pub bezeichnung: String,
    pub wert_fl: Option<i64>,
    pub wert_text: Option<String>,
    pub datum_text: Option<String>,
    pub jahr: Option<i32>,
    /// Kennung der Zeile im Lesepult, wenn das Gebäude von dort kommt. Zwei Schätzungen desselben
    /// Gebäudes haben dieselbe.
    #[serde(skip)]
    pub zeile: Option<String>,
}

/// Kennung einer Quelle im Export: Signatur ohne Satzzeichen, klein („B VII 4“ → „bvii4“).
fn quellen_id(id: i64, signatur: Option<&str>) -> String {
    let s: String = signatur
        .unwrap_or("")
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    if s.is_empty() { format!("q{id}") } else { s }
}

/// Die offenen Prüfgründe einer Fundstelle (in der Datei mit „; “ verbunden).
fn pruefgruende(text: Option<String>) -> Vec<String> {
    text.map(|t| {
        t.split(TRENNER)
            .map(str::trim)
            .filter(|g| !g.is_empty())
            .map(str::to_string)
            .collect()
    })
    .unwrap_or_default()
}

/// Die Besitzerfolge in Stufen; `als` nennt das Haus einer Fundstelle, wenn es nicht das
/// eigene ist.
fn besitzerfolge(
    folge: &[Besitzer],
    ids: &HashMap<i64, String>,
    als: impl Fn(i64) -> Option<HausVerweis>,
) -> Vec<ExportStufe> {
    stufen(folge)
        .into_iter()
        .map(|stufe| ExportStufe {
            nachfolger: stufe.first().is_some_and(|b| b.nachfolger),
            besitzer: stufe
                .iter()
                .map(|b| ExportBesitzer {
                    name: b.name.clone(),
                    person_ids: b.person_ids.iter().map(|&i| person_id(i)).collect(),
                    berufe: b.berufe.clone(),
                    ab: b.ab,
                    bis: b.bis,
                    genannt: b.genannt.map(|(a, z)| [a, z]),
                    zeitraum_quellen: b.zeitraum_quellen.map(|(a, z)| [a, z]),
                    gesichert: b.gesichert,
                    belege: b
                        .belege
                        .iter()
                        .map(|x| ExportBeleg {
                            quelle: ids
                                .get(&x.quelle_id)
                                .cloned()
                                .unwrap_or_else(|| format!("q{}", x.quelle_id)),
                            angabe: x.angabe.clone(),
                            rolle: x.rolle.clone(),
                            jahr: x.jahr,
                            name_original: x.name_original.clone(),
                            als: als(x.fundstelle_id),
                            ki_offen: x.pruefstand.ki_offen(),
                            unsicher: !x.pruefstand.zaehlt(),
                        })
                        .collect(),
                })
                .collect(),
        })
        .collect()
}

/// id, Vorname, Nachname, Beruf, Vater einer Person.
type PersonZeile = (i64, String, String, Option<String>, Option<i64>);

/// Kennung einer Person im Export („p12“).
fn person_id(id: i64) -> String {
    format!("p{id}")
}

/// Aktuelle Zeit als RFC 3339 in UTC, z. B. „2026-11-16T10:00:00Z“ (für `erzeugt`).
pub fn jetzt() -> String {
    let sek = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs()) as i64;
    zeitstempel(sek)
}

/// Sekunden seit 1970 als RFC 3339 in UTC.
pub fn zeitstempel(sek: i64) -> String {
    let (tage, rest) = (sek.div_euclid(86_400), sek.rem_euclid(86_400));
    // Tage seit 1970 → Datum (Howard Hinnant, „civil_from_days“)
    let z = tage + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let tag = doy - (153 * mp + 2) / 5 + 1;
    let monat = if mp < 10 { mp + 3 } else { mp - 9 };
    let jahr = yoe + era * 400 + i64::from(monat <= 2);
    format!(
        "{jahr:04}-{monat:02}-{tag:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// Als lesbares JSON (UTF-8, Umlaute nicht maskiert).
pub fn als_json(export: &Export) -> String {
    serde_json::to_string_pretty(export).expect("Export ist immer serialisierbar")
}

impl Projekt {
    /// Stellt den Export zusammen. `erzeugt` ist der Zeitstempel (RFC 3339).
    pub fn exportieren(&self, erzeugt: &str) -> Result<Export> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT s.id, s.titel, s.signatur, s.archiv, s.von, s.bis, s.bearbeitung, s.typ, \
             s.abschrift_von FROM sources s \
             WHERE s.id NOT IN (SELECT source_id FROM lesepult_baende) \
             OR EXISTS (SELECT 1 FROM citations c WHERE c.source_id = s.id \
             AND c.id NOT IN (SELECT id FROM lesepult_fundstellen_daneben)) ORDER BY {QUELLEN_REIHENFOLGE}"
        ))?;
        let roh: Vec<(i64, Option<i64>, ExportQuelle)> = stmt
            .query_map([], |r| {
                let id: i64 = r.get(0)?;
                let signatur: Option<String> = r.get(2)?;
                Ok((
                    id,
                    r.get(8)?,
                    ExportQuelle {
                        id: quellen_id(id, signatur.as_deref()),
                        titel: r.get(1)?,
                        signatur,
                        archiv: r.get(3)?,
                        von: r.get(4)?,
                        bis: r.get(5)?,
                        bearbeitung: r.get(6)?,
                        typ: r.get(7)?,
                        abschrift_von: None,
                    },
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let ids: HashMap<i64, String> = roh.iter().map(|(id, _, q)| (*id, q.id.clone())).collect();
        let quellen = roh
            .into_iter()
            .map(|(_, von, mut q)| {
                q.abschrift_von = von.and_then(|v| ids.get(&v).cloned());
                q
            })
            .collect();

        // Häuser mit Fundstellen: id → (Zählung, Nummer)
        let mut stmt = self.conn.prepare(
            "SELECT h.id, h.zaehlung_id, z.name, h.hausnummer, h.sortierung FROM houses h \
             JOIN zaehlungen z ON z.id = h.zaehlung_id \
             WHERE EXISTS (SELECT 1 FROM citations c WHERE c.haus_id = h.id \
             AND c.id NOT IN (SELECT id FROM lesepult_fundstellen_daneben)) \
             ORDER BY h.sortierung, h.hausnummer, z.von, z.id",
        )?;
        let liste: Vec<(i64, i64, String, String, f64)> = stmt
            .query_map([], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let verweise: HashMap<i64, HausVerweis> = liste
            .iter()
            .map(|(id, _, z, nr, _)| {
                (
                    *id,
                    HausVerweis {
                        zaehlung: z.clone(),
                        nr: nr.clone(),
                    },
                )
            })
            .collect();
        let mut stmt = self
            .conn
            .prepare("SELECT id, haus_id FROM citations WHERE haus_id IS NOT NULL")?;
        let fundstelle_haus: HashMap<i64, i64> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;

        let mut haeuser = Vec::new();
        for (haus_id, zaehlung_id, zaehlung, nr, sort) in &liste {
            let folge = self
                .haus_ansicht_in(*zaehlung_id, nr)?
                .map(|a| a.besitzerfolge())
                .unwrap_or_default();
            let als = |fundstelle: i64| {
                fundstelle_haus
                    .get(&fundstelle)
                    .filter(|h| *h != haus_id)
                    .and_then(|h| verweise.get(h))
                    .cloned()
            };
            haeuser.push(ExportHaus {
                nr: nr.clone(),
                sort: *sort,
                zaehlung: zaehlung.clone(),
                fundstellen: self.fundstellen(*haus_id, &ids)?,
                besitzerfolge: besitzerfolge(&folge, &ids, als),
            });
        }
        Ok(Export {
            format: FORMAT.into(),
            erzeugt: erzeugt.into(),
            quellen,
            zaehlungen: self.export_zaehlungen()?,
            haeuser,
            zuordnungen: self.export_zuordnungen()?,
            personen: self.export_personen()?,
            plaene: self.export_plaene(&verweise.into_values().collect())?,
        })
    }

    /// Zählungen mit Häusern im Export oder mit Plänen, nach Beginn.
    fn export_zaehlungen(&self) -> Result<Vec<ExportZaehlung>> {
        let mut stmt = self.conn.prepare(
            "SELECT z.name, z.von, z.bis FROM zaehlungen z \
             WHERE EXISTS (SELECT 1 FROM houses h JOIN citations c ON c.haus_id = h.id \
                           WHERE h.zaehlung_id = z.id AND c.id NOT IN (SELECT id FROM lesepult_fundstellen_daneben)) \
                OR EXISTS (SELECT 1 FROM plaene p WHERE p.zaehlung_id = z.id) \
             ORDER BY z.von IS NULL, z.von, z.id",
        )?;
        let liste = stmt
            .query_map([], |r| {
                Ok(ExportZaehlung {
                    name: r.get(0)?,
                    von: r.get(1)?,
                    bis: r.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(liste)
    }

    /// Zuordnungen früher → später ohne abgelehnte, nach alter Zählung und Nummer.
    fn export_zuordnungen(&self) -> Result<Vec<ExportZuordnung>> {
        let mut stmt = self.conn.prepare(
            "SELECT za.name, ha.hausnummer, zn.name, hn.hausnummer, a.status, a.begruendung \
             FROM haus_zuordnungen a \
             JOIN houses ha ON ha.id = a.haus_id JOIN zaehlungen za ON za.id = ha.zaehlung_id \
             JOIN houses hn ON hn.id = a.ziel_id JOIN zaehlungen zn ON zn.id = hn.zaehlung_id \
             WHERE a.status != 'abgelehnt' \
             ORDER BY za.von, za.id, ha.sortierung, ha.hausnummer, zn.von, zn.id, hn.sortierung",
        )?;
        let liste = stmt
            .query_map([], |r| {
                Ok(ExportZuordnung {
                    alt: HausVerweis {
                        zaehlung: r.get(0)?,
                        nr: r.get(1)?,
                    },
                    neu: HausVerweis {
                        zaehlung: r.get(2)?,
                        nr: r.get(3)?,
                    },
                    status: r.get(4)?,
                    begruendung: r.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(liste)
    }

    /// Alle Personen mit mindestens einer Nennung an einer Fundstelle eines Hauses.
    fn export_personen(&self) -> Result<Vec<ExportPersonEintrag>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT p.id, p.vorname, p.nachname, p.beruf, CASE WHEN EXISTS (SELECT 1 \
             FROM lesepult_nennungen n JOIN events e ON e.id = n.event_id \
             WHERE e.person_id = p.id AND n.vater_gesetzt = 1) THEN NULL ELSE p.vater_id END \
             FROM persons p \
             WHERE EXISTS (SELECT 1 FROM events e JOIN event_citations ec ON ec.event_id = e.id \
                           JOIN citations c ON c.id = ec.citation_id \
                           WHERE e.person_id = p.id AND c.haus_id IS NOT NULL \
                           AND e.id NOT IN ({})) \
             ORDER BY p.nachname, p.vorname, p.id",
            ereignisse_daneben()
        ))?;
        let roh: Vec<PersonZeile> = stmt
            .query_map([], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let da: HashSet<i64> = roh.iter().map(|p| p.0).collect();
        // Berufe der Nennungen in der Reihenfolge der Erfassung
        let mut berufe: HashMap<i64, Vec<String>> = HashMap::new();
        for (id, _, _, beruf, _) in &roh {
            if let Some(b) = beruf.as_deref().map(str::trim).filter(|b| !b.is_empty()) {
                berufe.entry(*id).or_default().push(b.to_string());
            }
        }
        let mut stmt = self.conn.prepare(&format!(
            "SELECT person_id, trim(beruf) FROM events \
             WHERE beruf IS NOT NULL AND trim(beruf) != '' \
             AND id NOT IN ({}) ORDER BY id",
            ereignisse_daneben()
        ))?;
        let mut zeilen = stmt.query([])?;
        while let Some(z) = zeilen.next()? {
            let (id, beruf): (i64, String) = (z.get(0)?, z.get(1)?);
            let liste = berufe.entry(id).or_default();
            if !liste.contains(&beruf) {
                liste.push(beruf);
            }
        }
        let mut soehne: HashMap<i64, Vec<String>> = HashMap::new();
        for (id, _, _, _, vater) in &roh {
            if let Some(v) = vater.filter(|v| da.contains(v)) {
                soehne.entry(v).or_default().push(person_id(*id));
            }
        }
        Ok(roh
            .into_iter()
            .map(|(id, vorname, nachname, _, vater)| ExportPersonEintrag {
                id: person_id(id),
                name: format!("{vorname} {nachname}").trim().to_string(),
                vorname,
                nachname,
                berufe: berufe.remove(&id).unwrap_or_default(),
                vater: vater.filter(|v| da.contains(v)).map(person_id),
                soehne: soehne.remove(&id).unwrap_or_default(),
            })
            .collect())
    }

    /// Pläne mit Flächen und Beschriftungen, ohne die SVG-Grundlage. `nr` steht nur bei
    /// Flächen, deren Haus im Export vorkommt.
    fn export_plaene(&self, haeuser: &HashSet<HausVerweis>) -> Result<Vec<ExportPlan>> {
        let mut liste = Vec::new();
        for info in self.plaene()? {
            let Some(a) = self.plan_ansicht(info.id)? else {
                continue;
            };
            let zaehlung = a.plan.zaehlung;
            let kommt_vor = |nr: &String| {
                haeuser.contains(&HausVerweis {
                    zaehlung: zaehlung.clone(),
                    nr: nr.clone(),
                })
            };
            liste.push(ExportPlan {
                zeichnungen: a
                    .zeichnungen
                    .into_iter()
                    .map(|z| ExportZeichnung {
                        art: z.art.als_text().into(),
                        name: z.name,
                        haeuser: z
                            .haeuser
                            .into_iter()
                            .map(|h| h.1)
                            .filter(kommt_vor)
                            .collect(),
                        punkte: z.punkte,
                        breiten: z.breiten,
                        von: z.von,
                        bis: z.bis,
                    })
                    .collect(),
                flaechen: a
                    .flaechen
                    .into_iter()
                    .map(|f| ExportFlaeche {
                        art: f.art.als_text().into(),
                        pfad: f.pfad,
                        nr: f.nr.filter(kommt_vor),
                        beschriftung: f.beschriftung,
                        name: f.name,
                        text: f.anker,
                        von: f.von,
                        bis: f.bis,
                    })
                    .collect(),
                beschriftungen: a
                    .beschriftungen
                    .into_iter()
                    .map(|b| ExportBeschriftung {
                        text: b.text,
                        x: b.x,
                        y: b.y,
                        groesse: b.groesse,
                        winkel: b.winkel,
                    })
                    .collect(),
                name: a.plan.name,
                zaehlung,
                jahr: a.plan.jahr,
                von: a.plan.von,
                bis: a.plan.bis,
                herkunft: a.plan.herkunft,
                rahmen: a.rahmen,
            });
        }
        Ok(liste)
    }

    fn fundstellen(
        &self,
        haus_id: i64,
        ids: &HashMap<i64, String>,
    ) -> Result<Vec<ExportFundstelle>> {
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT c.id, c.source_id, c.angabe, c.zeilen_von, c.zeilen_bis, c.status, \
             c.originaltext, c.lage, c.bemerkung, c.pruefgrund, \
             c.durchgang_id IS NOT NULL OR l.ki_offen IS NOT NULL, {PRUEFSTAND} \
             FROM citations c LEFT JOIN lesepult_eintraege l ON l.citation_id = c.id \
             JOIN sources s ON s.id = c.source_id WHERE c.haus_id = ?1 \
             AND c.id NOT IN (SELECT id FROM lesepult_fundstellen_daneben) \
             ORDER BY {QUELLEN_REIHENFOLGE}, c.zeilen_von, c.id"
        ))?;
        let zeilen: Vec<(i64, ExportFundstelle)> = stmt
            .query_map([haus_id], |r| {
                let quelle: i64 = r.get(1)?;
                let von: Option<u32> = r.get(3)?;
                let bis: Option<u32> = r.get(4)?;
                let original: Option<String> = r.get(6)?;
                Ok((
                    r.get(0)?,
                    ExportFundstelle {
                        quelle: ids
                            .get(&quelle)
                            .cloned()
                            .unwrap_or_else(|| format!("q{quelle}")),
                        angabe: r.get(2)?,
                        zeilen: von.zip(bis).map(|(a, b)| [a, b]),
                        status: r.get(5)?,
                        pruefgrund: pruefgruende(r.get(9)?),
                        von_ki: r.get(10)?,
                        unsicher: !Pruefstand::aus(r.get(11)?).zaehlt(),
                        original: original
                            .map(|t| t.split('\n').map(str::to_string).collect())
                            .unwrap_or_default(),
                        lage: r.get(7)?,
                        bemerkung: r.get(8)?,
                        personen: Vec::new(),
                        gebaeude: Vec::new(),
                    },
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut liste = Vec::new();
        for (id, mut f) in zeilen {
            f.personen = self.personen(id)?;
            f.gebaeude = self.gebaeude(id)?;
            liste.push(f);
        }
        Ok(liste)
    }

    fn personen(&self, fundstelle: i64) -> Result<Vec<ExportPerson>> {
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT p.vorname, p.nachname, e.name_original, e.zusatz, e.beruf, e.typ, \
             e.reihenfolge, e.datum_text, e.jahr, p.id FROM event_citations ec \
             JOIN events e ON e.id = ec.event_id JOIN persons p ON p.id = e.person_id \
             WHERE ec.citation_id = ?1 \
             AND e.id NOT IN ({}) \
             ORDER BY e.reihenfolge, e.id",
            ereignisse_daneben()
        ))?;
        let liste = stmt
            .query_map([fundstelle], |r| {
                let vorname: String = r.get(0)?;
                let nachname: String = r.get(1)?;
                Ok(ExportPerson {
                    person_id: person_id(r.get(9)?),
                    name: format!("{vorname} {nachname}").trim().to_string(),
                    original: r.get(2)?,
                    zusatz: r.get(3)?,
                    beruf: r.get(4)?,
                    rolle: r.get(5)?,
                    reihenfolge: r.get(6)?,
                    datum_text: r.get(7)?,
                    jahr: r.get(8)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(liste)
    }

    pub(crate) fn gebaeude(&self, fundstelle: i64) -> Result<Vec<ExportGebaeude>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT b.bezeichnung, b.wert_fl, b.wert_text, b.datum_text, b.datum, z.kennung \
             FROM buildings b LEFT JOIN lesepult_zeilen z ON z.building_id = b.id \
             WHERE b.citation_id = ?1 ORDER BY b.id",
        )?;
        let liste = stmt
            .query_map([fundstelle], |r| {
                let datum_text: Option<String> = r.get(3)?;
                let datum: Option<String> = r.get(4)?;
                let jahr = match (&datum, &datum_text) {
                    (Some(d), _) => jahr_aus(d, Some(d)),
                    (None, Some(t)) => jahr_aus(t, None),
                    _ => None,
                };
                Ok(ExportGebaeude {
                    bezeichnung: r.get(0)?,
                    wert_fl: r.get(1)?,
                    wert_text: r.get(2)?,
                    datum_text,
                    jahr,
                    zeile: r
                        .get::<_, Option<String>>(5)?
                        .map(|k| k.split('/').next().unwrap_or_default().to_string()),
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(liste)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::*;

    fn quelle4() -> NeueQuelle {
        NeueQuelle {
            titel: "Brandkataster B VII 4".into(),
            typ: Some("Brandkataster".into()),
            signatur: Some("B VII 4".into()),
            archiv: Some("Gemeindearchiv Zellingen".into()),
            von: Some(1817),
            bis: Some(1871),
            bearbeitung: Some("Abschrift".into()),
        }
    }

    fn fundstelle(
        q: QuelleId,
        h: HausId,
        angabe: &str,
        zeilen: (u32, u32),
        original: &str,
    ) -> NeueFundstelle {
        NeueFundstelle {
            quelle: q,
            haus: Some(h),
            angabe: angabe.into(),
            originaltext: Some(original.into()),
            zeilen: Some(zeilen),
            pruefgruende: vec![],
            lage: None,
            bemerkung: None,
        }
    }

    fn beispiel() -> (tempfile::TempDir, Projekt) {
        let dir = tempfile::tempdir().unwrap();
        let mut p = Projekt::neu(&dir.path().join("e.hausgeschichte")).unwrap();
        p.transaktion(|s| {
            let q = s.quelle_anlegen(&quelle4())?;
            let h101 = s.haus("101")?;
            s.haus("5")?;
            let h3 = s.haus("3")?;
            let f = s.fundstelle_anlegen(&fundstelle(
                q,
                h101,
                "Nr. 101, fortl. Nr. 48",
                (1090, 1095),
                "101\t48\tAdam Rein\n\t\tWohnhaus\t370\t1. Oktober 1817",
            ))?;
            let adam = s.person_im_haus(
                h101,
                &NeuePerson {
                    vorname: "Adam".into(),
                    nachname: "Rein".into(),
                    ..Default::default()
                },
            )?;
            s.ereignis_anlegen(
                &NeuesEreignis {
                    person: adam,
                    haus: Some(h101),
                    typ: "Besitzer".into(),
                    jahr: None,
                    datum_text: None,
                    datum: None,
                    reihenfolge: Some(1),
                    name_original: Some("Adam Rein".into()),
                    beruf: None,
                    zusatz: None,
                    notizen: Some("intern".into()),
                    folge: None,
                },
                f,
            )?;
            s.gebaeude_anlegen(&NeuesGebaeude {
                fundstelle: f,
                haus: Some(h101),
                bezeichnung: "Wohnhaus".into(),
                wert_fl: Some(370),
                wert_text: Some("370".into()),
                datum_text: Some("1. Oktober 1817".into()),
                datum: Some("1817-10-01".into()),
            })?;
            let f3 =
                s.fundstelle_anlegen(&fundstelle(q, h3, "Nr. 3, fortl. Nr. 2", (25, 47), "3\t2"))?;
            let k = s.person_im_haus(
                h3,
                &NeuePerson {
                    vorname: "Kilian".into(),
                    nachname: "Heßdörffer".into(),
                    beruf: Some("Müller".into()),
                    ..Default::default()
                },
            )?;
            s.ereignis_anlegen(
                &NeuesEreignis {
                    person: k,
                    haus: Some(h3),
                    typ: "Besitzer".into(),
                    jahr: None,
                    datum_text: None,
                    datum: None,
                    reihenfolge: Some(1),
                    name_original: Some("Kilian Heßdörffer Müller".into()),
                    beruf: None,
                    zusatz: None,
                    notizen: None,
                    folge: None,
                },
                f3,
            )?;
            Ok(())
        })
        .unwrap();
        (dir, p)
    }

    #[test]
    fn export_struktur() {
        let (_d, p) = beispiel();
        let export = p.exportieren("2026-11-16T10:00:00Z").unwrap();
        let json: serde_json::Value = serde_json::from_str(&als_json(&export)).unwrap();
        assert_eq!(json["format"], "hausgeschichte/1");
        assert_eq!(json["erzeugt"], "2026-11-16T10:00:00Z");
        assert_eq!(json["quellen"][0]["id"], "bvii4");
        assert_eq!(json["quellen"][0]["archiv"], "Gemeindearchiv Zellingen");
        let nummern: Vec<&str> = json["haeuser"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h["nr"].as_str().unwrap())
            .collect();
        assert_eq!(nummern, vec!["3", "101"], "Haus 5 ohne Fundstelle fehlt");
        assert_eq!(json["haeuser"][1]["zaehlung"], "Hausnummern");
        assert_eq!(json["quellen"][0]["abschrift_von"], serde_json::Value::Null);
        assert_eq!(json["zuordnungen"], serde_json::json!([]));
        assert_eq!(json["plaene"], serde_json::json!([]));
        let kilian = json["personen"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == "Kilian Heßdörffer")
            .unwrap();
        assert_eq!(kilian["berufe"], serde_json::json!(["Müller"]));
        assert_eq!(
            json["haeuser"][0]["fundstellen"][0]["personen"][0]["person_id"],
            kilian["id"]
        );
        let f = &json["haeuser"][1]["fundstellen"][0];
        assert_eq!(f["quelle"], "bvii4");
        assert_eq!(f["angabe"], "Nr. 101, fortl. Nr. 48");
        assert_eq!(f["zeilen"], serde_json::json!([1090, 1095]));
        assert_eq!(f["status"], "ok");
        assert_eq!(f["pruefgrund"], serde_json::json!([]));
        assert_eq!(f["original"][0], "101\t48\tAdam Rein");
        assert_eq!(
            f["personen"][0],
            serde_json::json!({"person_id":"p1","name":"Adam Rein","original":"Adam Rein","zusatz":null,"beruf":null,
                "rolle":"Besitzer","reihenfolge":1,"datum_text":null,"jahr":null})
        );
        assert_eq!(
            f["gebaeude"][0],
            serde_json::json!({"bezeichnung":"Wohnhaus","wert_fl":370,"wert_text":"370",
                "datum_text":"1. Oktober 1817","jahr":1817})
        );
    }

    #[test]
    fn export_ohne_ids_und_notizen() {
        let (_d, p) = beispiel();
        let text = als_json(&p.exportieren("2026-11-16T10:00:00Z").unwrap());
        let json: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert!(!text.contains("notizen"));
        assert!(!text.contains("intern"));
        for haus in json["haeuser"].as_array().unwrap() {
            assert!(haus.get("id").is_none());
        }
    }

    #[test]
    fn zeitstempel_bekannt() {
        assert_eq!(zeitstempel(0), "1970-01-01T00:00:00Z");
        assert_eq!(zeitstempel(1_709_164_800), "2024-02-29T00:00:00Z");
        assert_eq!(jetzt().len(), 20);
    }

    #[test]
    fn export_umlaute_roh() {
        let (_d, p) = beispiel();
        let text = als_json(&p.exportieren("2026-11-16T10:00:00Z").unwrap());
        assert!(text.contains("Heßdörffer"));
        assert!(!text.contains("\\u00df"));
    }
}
