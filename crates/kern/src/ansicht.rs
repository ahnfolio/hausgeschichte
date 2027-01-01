//! Lesende Ansichtsmodelle für die App: Häuser, Hausansicht, Quellen, Fundstellen.

use std::collections::HashMap;

use rusqlite::{OptionalExtension, params};

use crate::abfragen::QUELLEN_REIHENFOLGE;
use crate::export::ExportGebaeude;
use crate::hausnummer::normalisieren;
use crate::lesepult::{EigeneAngabe, angaben_aus};
use crate::{Projekt, Result};

/// Ein Haus in der Übersicht.
#[derive(Debug, Clone, PartialEq)]
pub struct HausKurz {
    pub zaehlung_id: i64,
    pub nr: String,
    pub sortierung: f64,
    /// Mindestens eine Fundstelle ist zu prüfen.
    pub pruefen: bool,
    pub fundstellen: u32,
    /// Erste und letzte Besitzer-Nennung über alle Quellen (nach Zeitraum der Quelle).
    pub erste: Option<String>,
    pub letzte: Option<String>,
}

/// Wie verlässlich eine Fundstelle ist. Unsicheres ist zu sehen, zählt aber erst, wenn ein Mensch
/// es geprüft hat, gleich ob eine KI oder ein Mensch unsicher war.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pruefstand {
    #[default]
    Geprueft,
    /// Eine KI war sich sicher: zählt, aber noch kein Mensch hat es angesehen.
    KiUngeprueft,
    KiUnsicher,
    Unsicher,
}

impl Pruefstand {
    /// Aus [`PRUEFSTAND`].
    pub(crate) fn aus(n: i64) -> Pruefstand {
        match n {
            0 => Pruefstand::Geprueft,
            1 => Pruefstand::KiUngeprueft,
            2 => Pruefstand::KiUnsicher,
            _ => Pruefstand::Unsicher,
        }
    }

    pub fn zaehlt(self) -> bool {
        matches!(self, Pruefstand::Geprueft | Pruefstand::KiUngeprueft)
    }

    /// Von einer KI und noch von keinem Menschen bestätigt.
    pub fn ki_offen(self) -> bool {
        matches!(self, Pruefstand::KiUngeprueft | Pruefstand::KiUnsicher)
    }

    /// Kennzeichen zum Anzeigen; leer, wenn es nichts zu sagen gibt.
    pub fn text(self) -> &'static str {
        match self {
            Pruefstand::Geprueft => "",
            Pruefstand::KiUngeprueft => tr!("KI, ungeprüft", "AI, not reviewed"),
            Pruefstand::KiUnsicher => tr!("KI, unsicher", "AI, uncertain"),
            Pruefstand::Unsicher => tr!("unsicher", "uncertain"),
        }
    }
}

/// [`Pruefstand`] als Zahl für `citations c` und `LEFT JOIN lesepult_eintraege l`.
pub(crate) const PRUEFSTAND: &str = "CASE \
     WHEN c.status = 'pruefen' AND c.durchgang_id IS NOT NULL AND c.pruefgrund IS 'von KI eingetragen' THEN 1 \
     WHEN c.status = 'pruefen' AND c.pruefgrund IS 'von KI erledigt' THEN 1 \
     WHEN c.status = 'pruefen' AND (c.durchgang_id IS NOT NULL OR l.ki_offen IS 1) THEN 2 \
     WHEN c.status = 'pruefen' THEN 3 WHEN l.ki_offen IS 1 THEN 1 ELSE 0 END";

#[derive(Debug, Clone, PartialEq)]
pub struct QuelleInfo {
    pub id: i64,
    pub zaehlung_id: i64,
    pub titel: String,
    pub typ: Option<String>,
    pub signatur: Option<String>,
    pub archiv: Option<String>,
    pub von: Option<i32>,
    pub bis: Option<i32>,
    pub bearbeitung: Option<String>,
    /// Diese Quelle ist eine Abschrift (Zweitschrift) jener Quelle.
    pub abschrift_von: Option<i64>,
    pub fundstellen: u64,
    pub pruefen: u64,
    /// Von einer KI angelegt.
    pub von_ki: bool,
    /// Hier kommen Einträge aus dem Lesepult an.
    pub aus_lesepult: bool,
    /// Zuletzt ins Lesepult umgezogen, Ortszeit („2026-12-28T14:05“).
    pub umgezogen: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NennungDetail {
    pub ereignis_id: i64,
    pub person_id: i64,
    pub vorname: String,
    pub nachname: String,
    pub beruf: Option<String>,
    pub zusatz: Option<String>,
    pub name_original: Option<String>,
    pub rolle: String,
    pub reihenfolge: Option<u32>,
    pub datum_text: Option<String>,
    pub jahr: Option<i32>,
    /// Wie die Nennung zur vorigen Nennung der Fundstelle steht.
    pub folge: Option<crate::Folge>,
    /// Was das Lesepult dazu sagt; nur bei Nennungen von dort.
    pub lesepult: Option<LesepultNennung>,
}

impl NennungDetail {
    /// „Vorname Nachname“, ohne Leerzeichen am Rand.
    pub fn name(&self) -> String {
        format!("{} {}", self.vorname, self.nachname)
            .trim()
            .to_string()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FundstelleDetail {
    pub id: i64,
    pub quelle_id: i64,
    pub quelle_titel: String,
    pub angabe: String,
    pub haus: Option<String>,
    pub zeilen: Option<(u32, u32)>,
    pub status_pruefen: bool,
    pub pruefstand: Pruefstand,
    /// Von einer KI eingetragen; mit `status_pruefen` noch von keinem Menschen bestätigt.
    pub von_ki: bool,
    pub pruefgruende: Vec<String>,
    pub original: Vec<String>,
    pub lage: Option<String>,
    pub bemerkung: Option<String>,
    pub nennungen: Vec<NennungDetail>,
    pub gebaeude: Vec<ExportGebaeude>,
    /// Gesetzt bei Fundstellen aus dem Lesepult.
    pub lesepult: Option<LesepultFundstelle>,
}

impl FundstelleDetail {
    /// Steht sie in Besitzerfolge, Wertgeschichte und Export? Aus dem Lesepult nur, was
    /// Besitzer oder Gebäude nennt und ein sicheres Haus hat.
    pub fn zaehlt(&self) -> bool {
        self.lesepult.as_ref().is_none_or(|l| l.zaehlt)
    }

    /// Aus dem Lesepult, und dort ist noch etwas offen.
    pub fn lesepult_offen(&self) -> bool {
        self.lesepult.is_some() && self.status_pruefen
    }
}

/// Was eine Fundstelle aus dem Lesepult von anderen unterscheidet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LesepultFundstelle {
    /// „Taufe“, „Tod“, „Trauung“ …
    pub art: String,
    /// Die Hausnummer steht nicht im Eintrag, das Lesepult hat sie erschlossen.
    pub haus_vermutet: bool,
    pub haus_grund: Option<String>,
    /// Siehe [`FundstelleDetail::zaehlt`].
    pub zaehlt: bool,
    /// Angaben aus eigenen Feldern, die es hier nicht gibt.
    pub angaben: Vec<EigeneAngabe>,
    /// Dort hat ihn eine KI gelesen.
    pub ki: Option<LesepultKi>,
}

/// Wer einen Eintrag aus dem Lesepult dort gelesen hat, wenn es eine KI war.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LesepultKi {
    /// Wenn das Lesepult es noch weiß.
    pub programm: Option<String>,
    /// Weder dort noch hier von einem Menschen bestätigt.
    pub offen: bool,
}

/// Was eine Nennung aus dem Lesepult von anderen unterscheidet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LesepultNennung {
    /// Rolle, wie sie im Lesepult heißt.
    pub rolle: Option<String>,
    /// Wohnt im genannten Haus.
    pub wohnt: bool,
    /// Nur Regeln haben sie mit anderen Nennungen zusammengefasst, kein Mensch.
    pub nach_regel: bool,
    /// Name mit Hilfe der Hausgeschichte gelesen: kein eigener Beleg.
    pub namenshilfe: bool,
    pub stand: Option<String>,
    pub herkunftsort: Option<String>,
    /// Felder, die nicht dastehen, sondern erschlossen sind.
    pub erschlossen: Option<String>,
    /// Ob sie dort wohnt, sagt die Quelle nicht (Besitzer im Brandkataster).
    pub wohnt_unbekannt: bool,
    pub angaben: Vec<EigeneAngabe>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QuelleImHaus {
    pub quelle: QuelleInfo,
    /// Gesetzt, wenn die Fundstellen über eine Zuordnung von einem Haus einer anderen
    /// Zählung stammen, etwa „Nr. 179 ½ (Zählung 1796)“.
    pub als: Option<String>,
    pub fundstellen: Vec<FundstelleDetail>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HausAnsicht {
    pub haus_id: i64,
    pub zaehlung_id: i64,
    pub zaehlung: String,
    /// Dasselbe Haus in anderen Zählungen (Vorschläge und sichere Zuordnungen).
    pub zuordnungen: Vec<crate::zaehlungen::HausZuordnung>,
    pub nr: String,
    pub vorher: Option<String>,
    pub nachher: Option<String>,
    pub lage: Option<String>,
    pub quellen: Vec<QuelleImHaus>,
}

/// Eine Zeile der Fundstellen-Tabelle einer Quelle.
#[derive(Debug, Clone, PartialEq)]
pub struct FundstelleZeile {
    pub id: i64,
    pub angabe: String,
    pub haus: Option<String>,
    pub zeilen: Option<(u32, u32)>,
    /// Besitzer in der Reihenfolge der Quelle, mit „, “ verbunden.
    pub besitzer: String,
    /// Hier anzusehen; siehe auch `pruefstand`.
    pub pruefen: bool,
    pub pruefstand: Pruefstand,
    pub von_ki: bool,
    pub aus_lesepult: bool,
    /// Siehe [`FundstelleDetail::zaehlt`]; sonst nennt `besitzer` alle Genannten.
    pub zaehlt: bool,
}

fn zeilen(von: Option<u32>, bis: Option<u32>) -> Option<(u32, u32)> {
    Some((von?, bis?))
}

impl Projekt {
    /// Alle Häuser mit mindestens einer Fundstelle, nach Hausnummer (alle Zählungen).
    pub fn haeuser_kurz(&self) -> Result<Vec<HausKurz>> {
        self.haeuser_liste(None)
    }

    /// Die Häuser einer Zählung mit mindestens einer Fundstelle.
    pub fn haeuser_kurz_in(&self, zaehlung: i64) -> Result<Vec<HausKurz>> {
        self.haeuser_liste(Some(zaehlung))
    }

    fn haeuser_liste(&self, zaehlung: Option<i64>) -> Result<Vec<HausKurz>> {
        let mut namen: HashMap<i64, (String, String)> = HashMap::new();
        let mut stmt = self.conn.prepare(&format!(
            "SELECT h.id, trim(p.vorname || ' ' || p.nachname) FROM events e \
             JOIN event_citations ec ON ec.event_id = e.id JOIN citations c ON c.id = ec.citation_id \
             JOIN sources s ON s.id = c.source_id JOIN persons p ON p.id = e.person_id \
             JOIN houses h ON h.id = c.haus_id WHERE e.typ = 'Besitzer' \
             AND c.id NOT IN (SELECT id FROM lesepult_fundstellen_daneben) \
             AND (?1 IS NULL OR h.zaehlung_id = ?1) \
             ORDER BY h.id, {QUELLEN_REIHENFOLGE}, c.zeilen_von, e.reihenfolge, e.id"
        ))?;
        let mut zeilen_ = stmt.query([zaehlung])?;
        while let Some(z) = zeilen_.next()? {
            let id: i64 = z.get(0)?;
            let name: String = z.get(1)?;
            namen
                .entry(id)
                .and_modify(|e| e.1 = name.clone())
                .or_insert((name.clone(), name));
        }
        let mut stmt = self.conn.prepare(
            "SELECT h.id, h.hausnummer, h.sortierung, count(c.id), max(c.id IN (SELECT id FROM zu_pruefen)), h.zaehlung_id \
             FROM houses h JOIN citations c ON c.haus_id = h.id \
             WHERE (?1 IS NULL OR h.zaehlung_id = ?1) \
             GROUP BY h.id ORDER BY h.zaehlung_id, h.sortierung, h.hausnummer",
        )?;
        let liste = stmt
            .query_map([zaehlung], |r| {
                let id: i64 = r.get(0)?;
                let (erste, letzte) = namen.get(&id).cloned().unzip();
                Ok(HausKurz {
                    zaehlung_id: r.get(5)?,
                    nr: r.get(1)?,
                    sortierung: r.get(2)?,
                    fundstellen: r.get(3)?,
                    pruefen: r.get::<_, i64>(4)? == 1,
                    erste,
                    letzte,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(liste)
    }

    /// Ein Haus mit allen Quellen und Fundstellen; `None`, wenn es die Nummer nicht gibt.
    /// Gibt es die Nummer in mehreren Zählungen, gilt die erste.
    pub fn haus_ansicht(&self, nr: &str) -> Result<Option<HausAnsicht>> {
        let Some(nr) = normalisieren(nr) else {
            return Ok(None);
        };
        let z: Option<i64> = self.conn.query_row(
            "SELECT min(zaehlung_id) FROM houses WHERE hausnummer = ?1",
            [&nr],
            |r| r.get(0),
        )?;
        match z {
            Some(z) => self.haus_ansicht_in(z, &nr),
            None => Ok(None),
        }
    }

    /// Ein Haus einer Zählung. Über sichere Zuordnungen kommen die Fundstellen desselben
    /// Hauses aus anderen Zählungen dazu (mit `als` gekennzeichnet).
    pub fn haus_ansicht_in(&self, zaehlung: i64, nr: &str) -> Result<Option<HausAnsicht>> {
        let Some(nr) = normalisieren(nr) else {
            return Ok(None);
        };
        let Some((haus_id, zaehlung_name)): Option<(i64, String)> = self
            .conn
            .query_row(
                "SELECT h.id, z.name FROM houses h JOIN zaehlungen z ON z.id = h.zaehlung_id \
                 WHERE h.zaehlung_id = ?1 AND h.hausnummer = ?2",
                params![zaehlung, &nr],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
        else {
            return Ok(None);
        };
        let mut stmt = self.conn.prepare(
            "SELECT hausnummer FROM houses h WHERE h.zaehlung_id = ?1 \
             AND EXISTS (SELECT 1 FROM citations c WHERE c.haus_id = h.id) \
             ORDER BY sortierung, hausnummer",
        )?;
        let reihe: Vec<String> = stmt
            .query_map([zaehlung], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let pos = reihe.iter().position(|x| *x == nr);
        let vorher = pos.and_then(|i| i.checked_sub(1)).map(|i| reihe[i].clone());
        let nachher = pos.and_then(|i| reihe.get(i + 1)).cloned();

        let zuordnungen = self.zuordnungen_des_hauses(haus_id)?;
        // eigenes Haus und sicher zugeordnete Häuser anderer Zählungen
        let mut haeuser: Vec<(i64, Option<String>)> = vec![(haus_id, None)];
        for z in zuordnungen
            .iter()
            .filter(|z| z.status == crate::zaehlungen::ZuordnungsStatus::Sicher)
        {
            haeuser.push((
                z.haus_id,
                Some(trf!("Nr. {} ({})", "No. {} ({})", z.nr, z.zaehlung)),
            ));
        }
        let mut stmt = self.conn.prepare(&format!(
            "SELECT c.id, c.source_id, c.haus_id FROM citations c JOIN sources s ON s.id = c.source_id \
             WHERE c.haus_id IN (SELECT value FROM json_each(?1)) \
             ORDER BY {QUELLEN_REIHENFOLGE}, c.zeilen_von, c.id"
        ))?;
        let liste = serde_json::to_string(&haeuser.iter().map(|h| h.0).collect::<Vec<_>>())
            .unwrap_or_else(|_| "[]".into());
        let ids: Vec<(i64, i64, i64)> = stmt
            .query_map([liste], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let infos: HashMap<i64, QuelleInfo> = self
            .quellen_info()?
            .into_iter()
            .map(|q| (q.id, q))
            .collect();
        let als: HashMap<i64, Option<String>> = haeuser.into_iter().collect();
        let mut quellen: Vec<QuelleImHaus> = Vec::new();
        let mut lage = None;
        for (id, quelle, haus) in ids {
            let Some(f) = self.fundstelle(id)? else {
                continue;
            };
            if f.lage.is_some() && haus == haus_id {
                lage = f.lage.clone();
            }
            let herkunft = als.get(&haus).cloned().flatten();
            match quellen.last_mut() {
                Some(q) if q.quelle.id == quelle && q.als == herkunft => q.fundstellen.push(f),
                _ => quellen.push(QuelleImHaus {
                    quelle: infos[&quelle].clone(),
                    als: herkunft,
                    fundstellen: vec![f],
                }),
            }
        }
        Ok(Some(HausAnsicht {
            haus_id,
            zaehlung_id: zaehlung,
            zaehlung: zaehlung_name,
            zuordnungen,
            nr,
            vorher,
            nachher,
            lage,
            quellen,
        }))
    }

    /// Alle Quellen mit Zahl der Fundstellen und der zu prüfenden.
    pub fn quellen_info(&self) -> Result<Vec<QuelleInfo>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT s.id, s.titel, s.signatur, s.archiv, s.von, s.bis, s.bearbeitung, count(c.id), s.typ, \
             coalesce(sum(c.id IN (SELECT id FROM zu_pruefen)), 0), \
             s.zaehlung_id, s.abschrift_von, s.durchgang_id IS NOT NULL, \
             EXISTS (SELECT 1 FROM lesepult_baende b WHERE b.source_id = s.id), \
             (SELECT max(ausgegeben) FROM ausleihen a WHERE a.source_id = s.id AND a.alles = 1) \
             FROM sources s LEFT JOIN citations c ON c.source_id = s.id \
             GROUP BY s.id ORDER BY {QUELLEN_REIHENFOLGE}"
        ))?;
        let liste = stmt
            .query_map([], |r| {
                Ok(QuelleInfo {
                    id: r.get(0)?,
                    zaehlung_id: r.get(10)?,
                    titel: r.get(1)?,
                    typ: r.get(8)?,
                    signatur: r.get(2)?,
                    archiv: r.get(3)?,
                    von: r.get(4)?,
                    bis: r.get(5)?,
                    bearbeitung: r.get(6)?,
                    abschrift_von: r.get(11)?,
                    von_ki: r.get(12)?,
                    aus_lesepult: r.get(13)?,
                    umgezogen: r.get(14)?,
                    fundstellen: r.get::<_, i64>(7)? as u64,
                    pruefen: r.get::<_, i64>(9)? as u64,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(liste)
    }

    /// Die Fundstellen einer Quelle in der Reihenfolge der Abschrift.
    pub fn fundstellen_der_quelle(
        &self,
        quelle: i64,
        nur_pruefen: bool,
    ) -> Result<Vec<FundstelleZeile>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT c.id, c.angabe, h.hausnummer, c.zeilen_von, c.zeilen_bis, c.status = 'pruefen' OR l.ki_offen IS 1, \
             (SELECT group_concat(trim(p.vorname || ' ' || p.nachname), ', ' ORDER BY e.reihenfolge, e.id) \
              FROM event_citations ec JOIN events e ON e.id = ec.event_id JOIN persons p ON p.id = e.person_id \
              WHERE ec.citation_id = c.id AND (e.typ = 'Besitzer' OR c.id IN (SELECT id FROM lesepult_fundstellen_daneben))), \
             c.durchgang_id IS NOT NULL, c.id IN (SELECT id FROM lesepult_fundstellen), \
             c.id NOT IN (SELECT id FROM lesepult_fundstellen_daneben), {PRUEFSTAND} \
             FROM citations c LEFT JOIN houses h ON h.id = c.haus_id \
             LEFT JOIN lesepult_eintraege l ON l.citation_id = c.id \
             WHERE c.source_id = ?1 AND (?2 = 0 OR c.id IN (SELECT id FROM zu_pruefen)) \
             ORDER BY c.zeilen_von, c.id"
        ))?;
        let liste = stmt
            .query_map(params![quelle, nur_pruefen], |r| {
                Ok(FundstelleZeile {
                    id: r.get(0)?,
                    angabe: r.get(1)?,
                    haus: r.get(2)?,
                    zeilen: zeilen(r.get(3)?, r.get(4)?),
                    pruefen: r.get(5)?,
                    pruefstand: Pruefstand::aus(r.get(10)?),
                    besitzer: r.get::<_, Option<String>>(6)?.unwrap_or_default(),
                    von_ki: r.get(7)?,
                    aus_lesepult: r.get(8)?,
                    zaehlt: r.get(9)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(liste)
    }

    /// Eine Fundstelle mit Originaltext, Nennungen (mit IDs) und Gebäuden.
    pub fn fundstelle(&self, id: i64) -> Result<Option<FundstelleDetail>> {
        let kopf = self
            .conn
            .query_row(
                &format!("SELECT c.source_id, s.titel, c.angabe, h.hausnummer, c.zeilen_von, c.zeilen_bis, c.status, \
                 c.pruefgrund, c.originaltext, c.lage, c.bemerkung, c.durchgang_id IS NOT NULL, \
                 l.kennung IS NOT NULL, l.haus_vermutet, l.haus_grund, l.stand ->> 'art', \
                 coalesce(l.zaehlt, 0), l.stand ->> 'werte', l.ki_offen, l.ki_programm, {PRUEFSTAND} FROM citations c \
                 LEFT JOIN lesepult_eintraege l ON l.citation_id = c.id \
                 JOIN sources s ON s.id = c.source_id LEFT JOIN houses h ON h.id = c.haus_id WHERE c.id = ?1"),
                [id],
                |r| {
                    let ki_offen: Option<bool> = r.get(18)?;
                    let grund: Option<String> = r.get(7)?;
                    let original: Option<String> = r.get(8)?;
                    Ok(FundstelleDetail {
                        id,
                        quelle_id: r.get(0)?,
                        quelle_titel: r.get(1)?,
                        angabe: r.get(2)?,
                        haus: r.get(3)?,
                        zeilen: zeilen(r.get(4)?, r.get(5)?),
                        status_pruefen: r.get::<_, String>(6)? == "pruefen",
                        pruefstand: Pruefstand::aus(r.get(20)?),
                        pruefgruende: grund
                            .iter()
                            .flat_map(|g| g.split("; "))
                            // im Lesepult ist die KI selbst kein Prüfgrund
                            .chain((ki_offen == Some(true)).then_some(crate::pruefarten::ART_KI))
                            .map(str::to_string)
                            .collect(),
                        original: original.map(|t| t.split('\n').map(str::to_string).collect()).unwrap_or_default(),
                        lage: r.get(9)?,
                        bemerkung: r.get(10)?,
                        von_ki: r.get(11)?,
                        lesepult: if r.get(12)? {
                            Some(LesepultFundstelle {
                                haus_vermutet: r.get(13)?,
                                haus_grund: r.get(14)?,
                                art: r.get::<_, Option<String>>(15)?.unwrap_or_default(),
                                zaehlt: r.get(16)?,
                                angaben: angaben_aus(r.get(17)?),
                                ki: match ki_offen {
                                    Some(offen) => Some(LesepultKi { programm: r.get(19)?, offen }),
                                    None => None,
                                },
                            })
                        } else {
                            None
                        },
                        nennungen: Vec::new(),
                        gebaeude: Vec::new(),
                    })
                },
            )
            .optional()?;
        let Some(mut f) = kopf else { return Ok(None) };
        let mut stmt = self.conn.prepare_cached(
            "SELECT e.id, p.id, p.vorname, p.nachname, e.beruf, e.zusatz, e.name_original, e.typ, \
             e.reihenfolge, e.datum_text, e.jahr, e.folge, l.kennung IS NOT NULL, l.wohnt = 'ja', \
             l.nach_regel, l.namenshilfe, l.stand ->> 'rolle_dort', l.stand ->> 'stand', \
             l.stand ->> 'herkunftsort', l.stand ->> 'erschlossen', \
             coalesce(l.wohnt = 'unbekannt', 0), l.stand ->> 'werte' FROM event_citations ec \
             JOIN events e ON e.id = ec.event_id \
             LEFT JOIN lesepult_nennungen l ON l.event_id = e.id \
             JOIN persons p ON p.id = e.person_id WHERE ec.citation_id = ?1 ORDER BY e.reihenfolge, e.id",
        )?;
        f.nennungen = stmt
            .query_map([id], |r| {
                Ok(NennungDetail {
                    ereignis_id: r.get(0)?,
                    person_id: r.get(1)?,
                    vorname: r.get(2)?,
                    nachname: r.get(3)?,
                    beruf: r.get(4)?,
                    zusatz: r.get(5)?,
                    name_original: r.get(6)?,
                    rolle: r.get(7)?,
                    reihenfolge: r.get(8)?,
                    datum_text: r.get(9)?,
                    jahr: r.get(10)?,
                    folge: r
                        .get::<_, Option<String>>(11)?
                        .as_deref()
                        .and_then(crate::Folge::aus_text),
                    lesepult: if r.get(12)? {
                        Some(LesepultNennung {
                            wohnt: r.get(13)?,
                            nach_regel: r.get(14)?,
                            namenshilfe: r.get(15)?,
                            rolle: r.get(16)?,
                            stand: r.get(17)?,
                            herkunftsort: r.get(18)?,
                            erschlossen: r.get(19)?,
                            wohnt_unbekannt: r.get(20)?,
                            angaben: angaben_aus(r.get(21)?),
                        })
                    } else {
                        None
                    },
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        f.gebaeude = self.gebaeude(id)?;
        Ok(Some(f))
    }

    /// IDs der zu prüfenden Fundstellen, optional nur einer Quelle, unsichere zuerst, sonst in
    /// der Reihenfolge der Prüfliste.
    pub fn pruef_ids(&self, quelle: Option<i64>) -> Result<Vec<i64>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT c.id FROM zu_pruefen z JOIN citations c ON c.id = z.id \
             JOIN sources s ON s.id = c.source_id WHERE (?1 IS NULL OR c.source_id = ?1) \
             ORDER BY z.sicher, {QUELLEN_REIHENFOLGE}, c.zeilen_von, c.id"
        ))?;
        let ids = stmt
            .query_map([quelle], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(ids)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::*;

    pub(crate) struct Beispiel {
        pub _dir: tempfile::TempDir,
        pub projekt: Projekt,
        pub b1: QuelleId,
        pub b4: QuelleId,
    }

    fn quelle(sig: &str, von: i32, bis: i32) -> NeueQuelle {
        NeueQuelle {
            titel: format!("Brandkataster {sig}"),
            typ: Some("Brandkataster".into()),
            signatur: Some(sig.into()),
            archiv: Some("Gemeindearchiv Zellingen".into()),
            von: Some(von),
            bis: Some(bis),
            bearbeitung: None,
        }
    }

    /// Haus 101, 101 ½ und 102 in B VII 1 und B VII 4; 102 in B VII 4 ist zu prüfen.
    pub(crate) fn beispiel() -> Beispiel {
        let dir = tempfile::tempdir().unwrap();
        let mut projekt = Projekt::neu(&dir.path().join("a.hausgeschichte")).unwrap();
        let (b1, b4) = projekt
            .transaktion(|s| {
                let b1 = s.quelle_anlegen(&quelle("B VII 1", 1796, 1805))?;
                let b4 = s.quelle_anlegen(&quelle("B VII 4", 1817, 1871))?;
                let fund = |q: QuelleId,
                            nr: &str,
                            angabe: &str,
                            z: (u32, u32),
                            gruende: Vec<&str>,
                            original: &str,
                            namen: &[(&str, &str, Option<&str>)]|
                 -> Result<()> {
                    let h = s.haus(nr)?;
                    let f = s.fundstelle_anlegen(&NeueFundstelle {
                        quelle: q,
                        haus: Some(h),
                        angabe: angabe.into(),
                        originaltext: Some(original.into()),
                        zeilen: Some(z),
                        pruefgruende: gruende.into_iter().map(String::from).collect(),
                        lage: None,
                        bemerkung: None,
                    })?;
                    for (i, (vor, nach, beruf)) in namen.iter().enumerate() {
                        let p = s.person_im_haus(
                            h,
                            &NeuePerson {
                                vorname: (*vor).into(),
                                nachname: (*nach).into(),
                                ..Default::default()
                            },
                        )?;
                        s.ereignis_anlegen(
                            &NeuesEreignis {
                                person: p,
                                haus: Some(h),
                                typ: "Besitzer".into(),
                                jahr: None,
                                datum_text: None,
                                datum: None,
                                reihenfolge: Some(i as u32 + 1),
                                name_original: Some(format!("{vor} {nach}")),
                                beruf: beruf.map(String::from),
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
                    b1,
                    "102",
                    "Nr. 102",
                    (396, 399),
                    vec![],
                    "102\t1-4\tGeorg Weber\t1 Haus\t400",
                    &[("Georg", "Weber", None)],
                )?;
                fund(
                    b4,
                    "101",
                    "Nr. 101, fortl. Nr. 48",
                    (1090, 1095),
                    vec![],
                    "101\t48\tAdam Rein",
                    &[("Adam", "Rein", None)],
                )?;
                fund(
                    b4,
                    "101 1/2",
                    "Nr. 101 ½",
                    (1113, 1115),
                    vec![],
                    "101 1/2\t\tMichel Goldstein",
                    &[("Michel", "Goldstein", None)],
                )?;
                fund(
                    b4,
                    "102",
                    "Nr. 102, fortl. Nr. 50",
                    (1122, 1136),
                    vec!["Datum ohne Person", "Gesamtwert"],
                    "102\t50\tGeorg Hofmann\n\t\tMarktschiffer\n\t\tnun\n\t\tWilhelm Günther",
                    &[
                        ("Georg", "Hofmann", Some("Marktschiffer")),
                        ("Wilhelm", "Günther", None),
                    ],
                )?;
                Ok((b1, b4))
            })
            .unwrap();
        Beispiel {
            _dir: dir,
            projekt,
            b1,
            b4,
        }
    }

    #[test]
    fn haeuser_kurz_sortiert_mit_pruefen() {
        let b = beispiel();
        let h = b.projekt.haeuser_kurz().unwrap();
        let nr: Vec<&str> = h.iter().map(|x| x.nr.as_str()).collect();
        assert_eq!(nr, ["101", "101 ½", "102"]);
        assert!(!h[0].pruefen);
        assert!(h[2].pruefen);
        assert_eq!(h[2].fundstellen, 2);
        assert_eq!(h[2].erste.as_deref(), Some("Georg Weber"));
        assert_eq!(h[2].letzte.as_deref(), Some("Wilhelm Günther"));
    }

    #[test]
    fn haus_ansicht_mit_nachbarn_und_gruenden() {
        let b = beispiel();
        let a = b.projekt.haus_ansicht("102").unwrap().unwrap();
        assert_eq!(a.vorher.as_deref(), Some("101 ½"));
        assert_eq!(a.nachher, None);
        assert_eq!(a.quellen.len(), 2);
        assert_eq!(a.quellen[0].quelle.titel, "Brandkataster B VII 1");
        let f = &a.quellen[1].fundstellen[0];
        assert_eq!(f.pruefgruende, ["Datum ohne Person", "Gesamtwert"]);
        assert!(f.status_pruefen);
        assert_eq!(f.original.len(), 4);
        let namen: Vec<String> = f
            .nennungen
            .iter()
            .map(|n| format!("{} {}", n.vorname, n.nachname))
            .collect();
        assert_eq!(namen, ["Georg Hofmann", "Wilhelm Günther"]);
        assert_eq!(f.nennungen[0].beruf.as_deref(), Some("Marktschiffer"));
        assert!(f.nennungen[0].ereignis_id > 0 && f.nennungen[0].person_id > 0);
        assert_eq!(
            b.projekt.haus_ansicht("101 1/2").unwrap().unwrap().nr,
            "101 ½"
        );
        assert!(b.projekt.haus_ansicht("999").unwrap().is_none());
    }

    #[test]
    fn quellen_und_fundstellen() {
        let b = beispiel();
        let q = b.projekt.quellen_info().unwrap();
        assert_eq!(q.len(), 2);
        assert_eq!((q[1].fundstellen, q[1].pruefen), (3, 1));
        let alle = b.projekt.fundstellen_der_quelle(b.b4.0, false).unwrap();
        assert_eq!(
            alle.iter().map(|f| f.angabe.as_str()).collect::<Vec<_>>(),
            [
                "Nr. 101, fortl. Nr. 48",
                "Nr. 101 ½",
                "Nr. 102, fortl. Nr. 50"
            ]
        );
        let markiert = b.projekt.fundstellen_der_quelle(b.b4.0, true).unwrap();
        assert_eq!(markiert.len(), 1);
        assert_eq!(markiert[0].besitzer, "Georg Hofmann, Wilhelm Günther");
        assert_eq!(markiert[0].haus.as_deref(), Some("102"));
        assert_eq!(
            b.projekt
                .fundstellen_der_quelle(b.b1.0, true)
                .unwrap()
                .len(),
            0
        );
    }

    #[test]
    fn fundstelle_und_pruef_ids() {
        let b = beispiel();
        let ids = b.projekt.pruef_ids(Some(b.b4.0)).unwrap();
        assert_eq!(ids.len(), 1);
        assert_eq!(b.projekt.pruef_ids(None).unwrap(), ids);
        assert!(b.projekt.pruef_ids(Some(b.b1.0)).unwrap().is_empty());
        let f = b.projekt.fundstelle(ids[0]).unwrap().unwrap();
        assert_eq!(f.angabe, "Nr. 102, fortl. Nr. 50");
        assert_eq!(f.quelle_titel, "Brandkataster B VII 4");
        assert_eq!(f.zeilen, Some((1122, 1136)));
        assert!(b.projekt.fundstelle(9999).unwrap().is_none());
    }
}
