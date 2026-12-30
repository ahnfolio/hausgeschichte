//! Grundstücke, Straßen und Häuser in der App zeichnen und ändern. Die Lage bestimmt immer ein
//! Mensch; gerechnet wird in [`form`].

use rusqlite::{Connection, OptionalExtension, params};

use super::form::{self, Eckenzug, Punkt};
use super::{FlaechenArt, PlanAnsicht, geometrie};
use crate::{Fehler, Projekt, Result, Schreiber};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ZeichnungArt {
    Grundstueck,
    Strasse,
}

impl ZeichnungArt {
    pub fn als_text(self) -> &'static str {
        match self {
            ZeichnungArt::Grundstueck => "grundstueck",
            ZeichnungArt::Strasse => "strasse",
        }
    }
}

/// Was man zu einem Grundstück oder einer Straße eintragen kann.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ZeichnungAngaben {
    /// Straßenname, beim Grundstück Name oder Flurnummer
    pub name: Option<String>,
    /// Hausnummern in der Zählung des Plans; nur beim Grundstück
    pub haeuser: Vec<String>,
    /// Gibt es ab diesem Jahr …
    pub von: Option<i32>,
    /// … und bis vor dieses Jahr
    pub bis: Option<i32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NeueZeichnung {
    pub art: ZeichnungArt,
    /// Ecken des Grundstücks oder Mittellinie der Straße
    pub punkte: Vec<Punkt>,
    /// Breite der Straße an jedem Punkt; beim Grundstück leer
    pub breiten: Vec<f64>,
    pub angaben: ZeichnungAngaben,
}

/// Ein gezeichnetes Grundstück oder eine Straße.
#[derive(Debug, Clone, PartialEq)]
pub struct Zeichnung {
    pub id: i64,
    pub art: ZeichnungArt,
    pub name: Option<String>,
    pub punkte: Vec<Punkt>,
    pub breiten: Vec<f64>,
    pub von: Option<i32>,
    pub bis: Option<i32>,
    /// Kennung und Nummer der Häuser, nach Nummer
    pub haeuser: Vec<(i64, String)>,
}

impl Zeichnung {
    /// Der Umriss zum Zeichnen und Anklicken.
    pub fn umriss(&self) -> Vec<Punkt> {
        match self.art {
            ZeichnungArt::Grundstueck => self.punkte.clone(),
            ZeichnungArt::Strasse => form::strassenumriss(&self.punkte, &self.breiten),
        }
    }

    pub fn enthaelt(&self, x: f64, y: f64) -> bool {
        match self.art {
            ZeichnungArt::Grundstueck => {
                geometrie::enthaelt(std::slice::from_ref(&self.punkte), x, y)
            }
            // je Stück, weil sich der Umriss einer kurvigen Straße kreuzen kann
            ZeichnungArt::Strasse => (1..self.punkte.len()).any(|i| {
                let stueck = |j: usize| {
                    let q = form::quer(&self.punkte, j);
                    let (p, b) = (self.punkte[j], self.breiten[j] / 2.0);
                    [
                        [p[0] + q[0] * b, p[1] + q[1] * b],
                        [p[0] - q[0] * b, p[1] - q[1] * b],
                    ]
                };
                let ([a, b], [c, d]) = (stueck(i - 1), stueck(i));
                geometrie::enthaelt(&[vec![a, c, d, b]], x, y)
            }),
        }
    }

    /// Gibt es das in diesem Jahr? Ohne Jahresangaben immer.
    pub fn gilt(&self, jahr: i32) -> bool {
        self.von.is_none_or(|v| v <= jahr) && self.bis.is_none_or(|b| jahr < b)
    }

    /// Teilen sich zwei Grundstücke ein Stück Grenze (mindestens zwei Ecken)?
    pub fn grenzt_an(&self, andere: &Zeichnung) -> bool {
        self.punkte
            .iter()
            .filter(|p| andere.punkte.iter().any(|q| form::abstand(**p, *q) < 1e-6))
            .count()
            > 1
    }

    pub fn angaben(&self) -> ZeichnungAngaben {
        ZeichnungAngaben {
            name: self.name.clone(),
            haeuser: self.haeuser.iter().map(|h| h.1.clone()).collect(),
            von: self.von,
            bis: self.bis,
        }
    }
}

impl PlanAnsicht {
    pub fn zeichnung(&self, id: i64) -> Option<&Zeichnung> {
        self.zeichnungen.iter().find(|z| z.id == id)
    }

    /// Nummern der Häuser, die in diesem Umriss stehen: ein Vorschlag beim Zeichnen.
    pub fn haeuser_in(&self, ring: &[Punkt]) -> Vec<String> {
        let ringe = [ring.to_vec()];
        let mut nr: Vec<String> = self
            .flaechen
            .iter()
            .filter(|f| {
                let [x, y] = f.mitte();
                geometrie::enthaelt(&ringe, x, y)
            })
            .filter_map(|f| f.nr.clone())
            .collect();
        nr.sort_by(|a, b| {
            let s = crate::hausnummer::sortierung;
            s(a).total_cmp(&s(b)).then(a.cmp(b))
        });
        nr.dedup();
        nr
    }

    fn im_rahmen(&self, [x, y]: Punkt) -> bool {
        let [rx, ry, rb, rh] = self.rahmen;
        x.is_finite() && y.is_finite() && (rx..=rx + rb).contains(&x) && (ry..=ry + rh).contains(&y)
    }
}

fn fehler<T>(text: &str) -> Result<T> {
    Err(Fehler::Ungueltig(text.into()))
}

fn weg<T>() -> Result<T> {
    fehler(tr!(
        "Das gibt es auf der Karte nicht mehr.",
        "This is no longer on the map."
    ))
}

fn punkte_json(punkte: &[Punkt], breiten: &[f64]) -> String {
    let liste: Vec<Vec<f64>> = punkte
        .iter()
        .enumerate()
        .map(|(i, p)| p.iter().copied().chain(breiten.get(i).copied()).collect())
        .collect();
    serde_json::to_string(&liste).unwrap_or_default()
}

/// Zeichnungen eines Plans, in der Reihenfolge, in der sie entstanden sind.
pub(super) fn zeichnungen(conn: &Connection, plan: i64) -> Result<Vec<Zeichnung>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, art, name, punkte, von, bis FROM plan_zeichnungen WHERE plan_id = ?1 ORDER BY id",
    )?;
    let mut liste: Vec<Zeichnung> = stmt
        .query_map([plan], |r| {
            let strasse = r.get::<_, String>(1)? == "strasse";
            let roh: Vec<Vec<f64>> =
                serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or_default();
            let roh: Vec<_> = roh.into_iter().filter(|p| p.len() >= 2).collect();
            Ok(Zeichnung {
                id: r.get(0)?,
                art: if strasse {
                    ZeichnungArt::Strasse
                } else {
                    ZeichnungArt::Grundstueck
                },
                name: r.get(2)?,
                punkte: roh.iter().map(|p| [p[0], p[1]]).collect(),
                breiten: if strasse {
                    roh.iter()
                        .map(|p| p.get(2).copied().unwrap_or(1.0))
                        .collect()
                } else {
                    Vec::new()
                },
                von: r.get(4)?,
                bis: r.get(5)?,
                haeuser: Vec::new(),
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut stmt = conn.prepare_cached(
        "SELECT zh.zeichnung_id, h.id, h.hausnummer FROM plan_zeichnung_haeuser zh \
         JOIN plan_zeichnungen z ON z.id = zh.zeichnung_id JOIN houses h ON h.id = zh.haus_id \
         WHERE z.plan_id = ?1 ORDER BY h.sortierung, h.hausnummer",
    )?;
    for zeile in stmt.query_map([plan], |r| {
        Ok((r.get::<_, i64>(0)?, r.get(1)?, r.get::<_, String>(2)?))
    })? {
        let (z, haus, nr) = zeile?;
        if let Some(z) = liste.iter_mut().find(|x| x.id == z) {
            z.haeuser.push((haus, nr));
        }
    }
    Ok(liste)
}

pub(crate) fn plan_der_zeichnung(conn: &Connection, id: i64) -> Result<Option<i64>> {
    Ok(conn
        .query_row(
            "SELECT plan_id FROM plan_zeichnungen WHERE id = ?1",
            [id],
            |r| r.get(0),
        )
        .optional()?)
}

pub(crate) fn zeichnung(conn: &Connection, id: i64) -> Result<Option<Zeichnung>> {
    let Some(plan) = plan_der_zeichnung(conn, id)? else {
        return Ok(None);
    };
    Ok(zeichnungen(conn, plan)?.into_iter().find(|z| z.id == id))
}

/// Trägt Name, Jahre und Häuser ein. Die Häuser müssen in der Zählung des Plans stehen.
pub(crate) fn angaben_setzen(s: &Schreiber, id: i64, a: &ZeichnungAngaben) -> Result<()> {
    let Some((zaehlung, art)) =
        s.tx.query_row(
            "SELECT p.zaehlung_id, z.art FROM plan_zeichnungen z JOIN plaene p ON p.id = z.plan_id \
             WHERE z.id = ?1",
            [id],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()?
    else {
        return weg();
    };
    if let (Some(von), Some(bis)) = (a.von, a.bis)
        && von >= bis
    {
        return fehler(tr!(
            "„Seit“ muss vor „bis“ liegen.",
            "“From” must be before “until”."
        ));
    }
    if art == "strasse" && !a.haeuser.is_empty() {
        return fehler(tr!(
            "Nur ein Grundstück kann zu Häusern gehören.",
            "Only a plot can belong to houses."
        ));
    }
    let name = a.name.as_deref().map(str::trim).filter(|n| !n.is_empty());
    s.tx.execute(
        "UPDATE plan_zeichnungen SET name = ?1, von = ?2, bis = ?3 WHERE id = ?4",
        params![name, a.von, a.bis, id],
    )?;
    s.tx.execute(
        "DELETE FROM plan_zeichnung_haeuser WHERE zeichnung_id = ?1",
        [id],
    )?;
    for nr in &a.haeuser {
        let (_, haus) = super::haus_der_nummer(&s.tx, zaehlung, nr)?;
        s.tx.execute(
            "INSERT OR IGNORE INTO plan_zeichnung_haeuser (zeichnung_id, haus_id) VALUES (?1, ?2)",
            params![id, haus],
        )?;
    }
    Ok(())
}

fn punkte_setzen(s: &Schreiber, id: i64, punkte: &[Punkt], breiten: &[f64]) -> Result<()> {
    s.tx.execute(
        "UPDATE plan_zeichnungen SET punkte = ?1 WHERE id = ?2",
        params![punkte_json(punkte, breiten), id],
    )?;
    Ok(())
}

fn vieleck_pruefen(ring: &[Punkt]) -> Result<()> {
    if form::kreuzt_sich(ring) {
        return fehler(tr!(
            "So würde sich die Grenze selbst kreuzen.",
            "This way the outline would cross itself."
        ));
    }
    if ring.len() < 3 || form::inhalt(ring) < 1e-9 {
        return fehler(tr!(
            "Es braucht mindestens drei Ecken, die nicht auf einer Linie liegen.",
            "At least three corners are needed that are not on one line."
        ));
    }
    Ok(())
}

fn strasse_pruefen(a: &PlanAnsicht, punkte: &[Punkt], breiten: &[f64]) -> Result<()> {
    if punkte.len() < 2 || form::abstand(punkte[0], punkte[1]) < 1e-9 && punkte.len() == 2 {
        return fehler(tr!(
            "Eine Straße braucht mindestens zwei Punkte.",
            "A street needs at least two points."
        ));
    }
    let hoechstens = a.rahmen[2].max(a.rahmen[3]);
    if breiten.len() != punkte.len()
        || breiten
            .iter()
            .any(|b| !b.is_finite() || *b <= 0.0 || *b > hoechstens)
    {
        return fehler(tr!(
            "Die Breite der Straße passt nicht.",
            "The width of the street does not fit."
        ));
    }
    Ok(())
}

fn rahmen_pruefen(a: &PlanAnsicht, punkte: &[Punkt], schon_da: &[Punkt]) -> Result<()> {
    // Geladene Pläne ragen manchmal über den Rand; was schon dort liegt, bleibt erlaubt
    if punkte
        .iter()
        .all(|p| a.im_rahmen(*p) || schon_da.contains(p))
    {
        return Ok(());
    }
    fehler(tr!(
        "Das ragt über den Rand des Plans hinaus.",
        "This extends beyond the edge of the plan."
    ))
}

fn ringe_pfad(ringe: &[Vec<Punkt>]) -> String {
    let stuecke: Vec<_> = ringe
        .iter()
        .flat_map(|r| {
            let p: Vec<(f64, f64)> = r.iter().map(|p| (p[0], p[1])).collect();
            geometrie::vieleck(&p, geometrie::Affin::EINS)
        })
        .collect();
    geometrie::pfad_text(&stuecke)
}

/// Bedingung für alle Nummern in derselben Form wie die Fläche `?1`.
const GESCHWISTER: &str = "plan_id = (SELECT plan_id FROM plan_flaechen WHERE id = ?1) \
     AND pfad = (SELECT pfad FROM plan_flaechen WHERE id = ?1) \
     AND kennung IS (SELECT kennung FROM plan_flaechen WHERE id = ?1)";

fn geschwister(conn: &Connection, id: i64) -> Result<Vec<i64>> {
    let liste: Vec<i64> = conn
        .prepare_cached(&format!(
            "SELECT id FROM plan_flaechen WHERE {GESCHWISTER} ORDER BY id"
        ))?
        .query_map([id], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    if liste.is_empty() { weg() } else { Ok(liste) }
}

impl Projekt {
    fn plan_noetig(&self, plan: i64) -> Result<PlanAnsicht> {
        match self.plan_ansicht(plan)? {
            Some(a) => Ok(a),
            None => fehler(tr!(
                "Diesen Plan gibt es nicht mehr.",
                "This plan no longer exists."
            )),
        }
    }

    fn plan_mit_zeichnung(&self, id: i64) -> Result<(PlanAnsicht, Zeichnung)> {
        let Some(plan) = plan_der_zeichnung(&self.conn, id)? else {
            return weg();
        };
        let a = self.plan_noetig(plan)?;
        match a.zeichnung(id).cloned() {
            Some(z) => Ok((a, z)),
            None => weg(),
        }
    }

    fn plan_mit_flaeche(&self, id: i64) -> Result<(PlanAnsicht, super::PlanFlaeche)> {
        let plan: Option<i64> = self
            .conn
            .query_row(
                "SELECT plan_id FROM plan_flaechen WHERE id = ?1",
                [id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(plan) = plan else { return weg() };
        let a = self.plan_noetig(plan)?;
        match a.flaeche(id).cloned() {
            Some(f) => Ok((a, f)),
            None => weg(),
        }
    }

    pub fn zeichnung(&self, id: i64) -> Result<Option<Zeichnung>> {
        zeichnung(&self.conn, id)
    }

    /// Wie viele Grundstücke oder Straßen auf einem Plan gezeichnet sind.
    pub fn zahl_der_zeichnungen(&self, plan: i64, art: ZeichnungArt) -> Result<u32> {
        Ok(self.conn.query_row(
            "SELECT count(*) FROM plan_zeichnungen WHERE plan_id = ?1 AND art = ?2",
            params![plan, art.als_text()],
            |r| r.get(0),
        )?)
    }

    /// Ein neues Grundstück oder eine neue Straße. Grenzt ein Grundstück an ein vorhandenes,
    /// teilen sich beide danach die Ecken auf der gemeinsamen Grenze.
    pub fn zeichnung_anlegen(&mut self, plan: i64, neu: &NeueZeichnung) -> Result<i64> {
        let a = self.plan_noetig(plan)?;
        rahmen_pruefen(&a, &neu.punkte, &[])?;
        // 0 steht für das neue Grundstück, das noch keine Kennung hat
        let mut ringe = Vec::new();
        let mut geaendert = Vec::new();
        match neu.art {
            ZeichnungArt::Grundstueck => {
                vieleck_pruefen(&neu.punkte)?;
                ringe = a.grundstuecke();
                ringe.push((0, neu.punkte.clone()));
                geaendert = nachbarn_verzahnen(&mut ringe, vec![0]);
            }
            ZeichnungArt::Strasse => strasse_pruefen(&a, &neu.punkte, &neu.breiten)?,
        }
        let punkte = ringe.last().map_or(&neu.punkte, |r| &r.1);
        let breiten: &[f64] = match neu.art {
            ZeichnungArt::Grundstueck => &[],
            ZeichnungArt::Strasse => &neu.breiten,
        };
        self.transaktion(|s| {
            s.tx.execute(
                "INSERT INTO plan_zeichnungen (plan_id, art, punkte) VALUES (?1, ?2, ?3)",
                params![plan, neu.art.als_text(), punkte_json(punkte, breiten)],
            )?;
            let id = s.tx.last_insert_rowid();
            angaben_setzen(s, id, &neu.angaben)?;
            for (n, ring) in ringe
                .iter()
                .filter(|r| r.0 != 0 && geaendert.contains(&r.0))
            {
                punkte_setzen(s, *n, ring, &[])?;
            }
            Ok(id)
        })
    }

    /// Name, Häuser und Jahre; die Form bleibt.
    pub fn zeichnung_angaben(&mut self, id: i64, angaben: &ZeichnungAngaben) -> Result<()> {
        self.transaktion(|s| angaben_setzen(s, id, angaben))
    }

    /// Neue Mittellinie und Breiten einer Straße.
    pub fn strasse_formen(&mut self, id: i64, punkte: &[Punkt], breiten: &[f64]) -> Result<()> {
        let (a, z) = self.plan_mit_zeichnung(id)?;
        if z.art != ZeichnungArt::Strasse {
            return fehler(tr!("Das ist keine Straße.", "This is not a street."));
        }
        strasse_pruefen(&a, punkte, breiten)?;
        rahmen_pruefen(&a, punkte, &z.punkte)?;
        self.transaktion(|s| punkte_setzen(s, id, punkte, breiten))
    }

    /// Ändert eine Ecke eines Grundstücks, auch bei allen Nachbarn, die sie teilen.
    pub fn grundstueck_ecke(&mut self, id: i64, zug: Eckenzug) -> Result<()> {
        let (a, z) = self.plan_mit_zeichnung(id)?;
        if z.art != ZeichnungArt::Grundstueck {
            return fehler(tr!("Das ist kein Grundstück.", "This is not a plot."));
        }
        let mut ringe = a.grundstuecke();
        let geaendert = form::ecke_ziehen(&mut ringe, id, zug);
        if geaendert.is_empty() {
            return fehler(tr!(
                "Ein Grundstück braucht mindestens drei Ecken.",
                "A plot needs at least three corners."
            ));
        }
        for (g, ring) in ringe.iter().filter(|r| geaendert.contains(&r.0)) {
            vieleck_pruefen(ring).map_err(|e| {
                if *g == id {
                    return e;
                }
                Fehler::Ungueltig(
                    tr!(
                        "So würde sich die Grenze des Nachbargrundstücks selbst kreuzen.",
                        "This way the outline of the neighbouring plot would cross itself."
                    )
                    .into(),
                )
            })?;
            rahmen_pruefen(&a, ring, &z.punkte)?;
        }
        let geaendert = nachbarn_verzahnen(&mut ringe, geaendert);
        self.transaktion(|s| {
            for (g, ring) in ringe.iter().filter(|r| geaendert.contains(&r.0)) {
                punkte_setzen(s, *g, ring, &[])?;
            }
            Ok(())
        })
    }

    /// Verschiebt ein ganzes Grundstück oder eine ganze Straße; Nachbarn bleiben liegen.
    pub fn zeichnung_verschieben(&mut self, id: i64, [dx, dy]: Punkt) -> Result<()> {
        let (a, z) = self.plan_mit_zeichnung(id)?;
        let punkte: Vec<Punkt> = z.punkte.iter().map(|p| [p[0] + dx, p[1] + dy]).collect();
        rahmen_pruefen(&a, &punkte, &[])?;
        if z.art == ZeichnungArt::Strasse {
            return self.transaktion(|s| punkte_setzen(s, id, &punkte, &z.breiten));
        }
        let mut ringe = a.grundstuecke();
        for r in ringe.iter_mut().filter(|r| r.0 == id) {
            r.1.clone_from(&punkte);
        }
        let geaendert = nachbarn_verzahnen(&mut ringe, vec![id]);
        self.transaktion(|s| {
            for (g, ring) in ringe.iter().filter(|r| geaendert.contains(&r.0)) {
                punkte_setzen(s, *g, ring, &[])?;
            }
            Ok(())
        })
    }

    pub fn zeichnung_loeschen(&mut self, id: i64) -> Result<()> {
        if self
            .conn
            .execute("DELETE FROM plan_zeichnungen WHERE id = ?1", [id])?
            == 0
        {
            return weg();
        }
        Ok(())
    }

    /// Zeichnet ein Haus als Umriss. Stand seine Nummer bisher nur als Punkt auf dem Plan,
    /// ersetzt der Umriss den Punkt. Ohne Nummer bleibt es ein Umriss ohne Haus.
    pub fn haus_zeichnen(
        &mut self,
        plan: i64,
        ring: &[Punkt],
        nummer: Option<&str>,
    ) -> Result<i64> {
        let a = self.plan_noetig(plan)?;
        vieleck_pruefen(ring)?;
        rahmen_pruefen(&a, ring, &[])?;
        let haus = match nummer.map(str::trim).filter(|n| !n.is_empty()) {
            Some(n) => Some(super::haus_der_nummer(&self.conn, a.plan.zaehlung_id, n)?.1),
            None => None,
        };
        let ringe = [ring.to_vec()];
        let [x, y] = form::innenpunkt(&ringe);
        self.transaktion(|s| {
            if haus.is_some() {
                s.tx.execute(
                    "DELETE FROM plan_flaechen WHERE plan_id = ?1 AND haus_id = ?2 AND art = 'punkt'",
                    params![plan, haus],
                )?;
            }
            s.tx.execute(
                "INSERT INTO plan_flaechen (plan_id, art, pfad, text_x, text_y, haus_id, \
                 reihenfolge, gezeichnet) VALUES (?1, ?2, ?3, ?4, ?5, ?6, \
                 (SELECT coalesce(max(reihenfolge), 0) + 1 FROM plan_flaechen WHERE plan_id = ?1), 1)",
                params![
                    plan,
                    FlaechenArt::Haus.als_text(),
                    ringe_pfad(&ringe),
                    x,
                    y,
                    haus
                ],
            )?;
            Ok(s.tx.last_insert_rowid())
        })
    }

    /// Hält vor der ersten Änderung fest, wie es im geladenen Plan stand.
    fn form_merken(s: &Schreiber, ids: &[i64]) -> Result<()> {
        for id in ids {
            s.tx.execute(
                "UPDATE plan_flaechen SET pfad_plan = pfad, text_plan_x = text_x, \
                 text_plan_y = text_y WHERE id = ?1 AND pfad_plan IS NULL AND gezeichnet = 0 \
                 AND art <> 'punkt'",
                [id],
            )?;
        }
        Ok(())
    }

    /// Neue Form einer Fläche, für alle Nummern, die darin stehen.
    pub fn flaeche_formen(&mut self, id: i64, ringe: &[Vec<Punkt>]) -> Result<()> {
        let (a, f) = self.plan_mit_flaeche(id)?;
        if f.art == FlaechenArt::Punkt {
            return fehler(tr!(
                "Ein Punkt hat keine Ecken. Er lässt sich verschieben oder durch einen Umriss ersetzen.",
                "A point has no corners. You can move it or replace it with an outline."
            ));
        }
        if ringe.is_empty() {
            return weg();
        }
        // was schon im geladenen Plan gekreuzt war, darf es bleiben
        if !f.ringe.iter().any(|r| form::kreuzt_sich(r)) {
            for r in ringe {
                vieleck_pruefen(r)?;
            }
        }
        let bisher: Vec<Punkt> = f.ringe.iter().flatten().copied().collect();
        for r in ringe {
            rahmen_pruefen(&a, r, &bisher)?;
        }
        let ids = geschwister(&self.conn, id)?;
        let pfad = ringe_pfad(ringe);
        let mitte = form::innenpunkt(ringe);
        self.transaktion(|s| {
            Self::form_merken(s, &ids)?;
            for g in &ids {
                s.tx.execute(
                    "UPDATE plan_flaechen SET pfad = ?1 WHERE id = ?2",
                    params![pfad, g],
                )?;
                // Eine Nummer, die nun daneben stünde, rückt hinein
                if let Some([x, y]) = a.flaeche(*g).map(super::PlanFlaeche::mitte)
                    && !geometrie::enthaelt(ringe, x, y)
                {
                    s.tx.execute(
                        "UPDATE plan_flaechen SET text_x = ?1, text_y = ?2 WHERE id = ?3",
                        params![mitte[0], mitte[1], g],
                    )?;
                }
            }
            Ok(())
        })
    }

    /// Verschiebt eine Fläche oder einen Punkt samt Beschriftung.
    pub fn flaeche_verschieben(&mut self, id: i64, [dx, dy]: Punkt) -> Result<()> {
        let (a, f) = self.plan_mit_flaeche(id)?;
        let m = f.umriss;
        if !a.im_rahmen([(m[0] + m[2]) / 2.0 + dx, (m[1] + m[3]) / 2.0 + dy]) {
            return rahmen_pruefen(&a, &[[f64::NAN, 0.0]], &[]);
        }
        let ids = geschwister(&self.conn, id)?;
        let pfad = geometrie::pfad_text(&geometrie::pfad_lesen(
            &f.pfad,
            geometrie::Affin::verschiebung(dx, dy),
        ));
        self.transaktion(|s| {
            Self::form_merken(s, &ids)?;
            for g in &ids {
                s.tx.execute(
                    "UPDATE plan_flaechen SET pfad = ?1, text_x = text_x + ?2, text_y = text_y + ?3 \
                     WHERE id = ?4",
                    params![pfad, dx, dy, g],
                )?;
            }
            Ok(())
        })
    }

    /// Stellt die Form aus dem geladenen Plan wieder her.
    pub fn flaeche_wie_im_plan(&mut self, id: i64) -> Result<()> {
        let ids = geschwister(&self.conn, id)?;
        let (a, f) = self.plan_mit_flaeche(id)?;
        let Some(pfad) = f.pfad_plan else {
            return Ok(());
        };
        let ringe = geometrie::ringe(&geometrie::pfad_lesen(&pfad, geometrie::Affin::EINS));
        let mitte = form::innenpunkt(&ringe);
        self.transaktion(|s| {
            for g in &ids {
                // Eine erst nach der Änderung dazugesetzte Nummer hat keine Stelle im Plan
                let [x, y] = a
                    .flaeche(*g)
                    .map(super::PlanFlaeche::mitte)
                    .filter(|m| geometrie::enthaelt(&ringe, m[0], m[1]))
                    .unwrap_or(mitte);
                s.tx.execute(
                    "UPDATE plan_flaechen SET pfad = pfad_plan, \
                     text_x = coalesce(text_plan_x, ?2), text_y = coalesce(text_plan_y, ?3), \
                     pfad_plan = NULL, text_plan_x = NULL, text_plan_y = NULL \
                     WHERE id = ?1 AND pfad_plan IS NOT NULL",
                    params![g, x, y],
                )?;
            }
            Ok(())
        })
    }

    /// Hausnummer und Name einer Fläche. Der Name gilt für alle Nummern derselben Form.
    pub fn flaeche_angaben(
        &mut self,
        id: i64,
        nummer: Option<&str>,
        name: Option<&str>,
    ) -> Result<()> {
        let (a, f) = self.plan_mit_flaeche(id)?;
        let nummer = nummer.map(str::trim).filter(|n| !n.is_empty());
        let haus = match nummer {
            Some(_) if f.art.ist_grundriss() => {
                return fehler(tr!(
                    "Wasser und Straßen haben keine Hausnummer.",
                    "Water and streets have no house number."
                ));
            }
            Some(n) => Some(super::haus_der_nummer(&self.conn, a.plan.zaehlung_id, n)?.1),
            None => None,
        };
        if haus.is_none() && f.art == FlaechenArt::Punkt {
            return fehler(tr!(
                "Ein Punkt braucht eine Hausnummer. Er lässt sich von der Karte nehmen.",
                "A point needs a house number. You can remove it from the map."
            ));
        }
        let ids = geschwister(&self.conn, id)?;
        if haus.is_some()
            && ids
                .iter()
                .any(|g| *g != id && a.flaeche(*g).is_some_and(|x| x.haus_id == haus))
        {
            return fehler(tr!(
                "Diese Hausnummer steht schon auf der Fläche.",
                "This house number is already on the area."
            ));
        }
        let name = name.map(str::trim).filter(|n| !n.is_empty());
        self.transaktion(|s| {
            s.tx.execute(
                "UPDATE plan_flaechen SET haus_id = ?1 WHERE id = ?2",
                params![haus, id],
            )?;
            for g in &ids {
                s.tx.execute(
                    "UPDATE plan_flaechen SET name = ?1 WHERE id = ?2",
                    params![name, g],
                )?;
            }
            Ok(())
        })
    }

    /// Nimmt eine Fläche von der Karte; das Haus bleibt im Projekt. Stehen mehrere Nummern in
    /// derselben Form, geht nur diese, die Form bleibt für die anderen.
    pub fn flaeche_loeschen(&mut self, id: i64) -> Result<()> {
        if self
            .conn
            .execute("DELETE FROM plan_flaechen WHERE id = ?1", [id])?
            == 0
        {
            return weg();
        }
        Ok(())
    }
}

/// Setzt gemeinsame Ecken zwischen `ids` und allen anderen; gibt alle geänderten zurück.
fn nachbarn_verzahnen(ringe: &mut [(i64, Vec<Punkt>)], mut ids: Vec<i64>) -> Vec<i64> {
    for i in 0..ringe.len() {
        if !ids.contains(&ringe[i].0) {
            continue;
        }
        for j in 0..ringe.len() {
            if i == j {
                continue;
            }
            let anderer = ringe[j].1.clone();
            form::verzahnen(&mut ringe[i].1, &anderer);
            let eigener = ringe[i].1.clone();
            if form::verzahnen(&mut ringe[j].1, &eigener) && !ids.contains(&ringe[j].0) {
                ids.push(ringe[j].0);
            }
        }
    }
    ids
}

impl PlanAnsicht {
    /// Ecken aller Grundstücke, für [`form::ecke_ziehen`].
    pub fn grundstuecke(&self) -> Vec<(i64, Vec<Punkt>)> {
        self.zeichnungen
            .iter()
            .filter(|z| z.art == ZeichnungArt::Grundstueck)
            .map(|z| (z.id, z.punkte.clone()))
            .collect()
    }
}

impl super::PlanFlaeche {
    /// Ecken zum Ziehen; angenäherte Kurven sind vereinfacht. Ein Punkt hat keine.
    pub fn ecken(&self) -> Vec<Vec<Punkt>> {
        if self.art == FlaechenArt::Punkt {
            return Vec::new();
        }
        let kurven = self.pfad.contains(['C', 'Q', 'c', 'q']);
        let [a, b, c, d] = self.umriss;
        let toleranz = if kurven {
            (c - a).max(d - b) * 0.004
        } else {
            0.0
        };
        self.ringe
            .iter()
            .map(|r| form::vereinfachen(r, toleranz))
            .collect()
    }
}
