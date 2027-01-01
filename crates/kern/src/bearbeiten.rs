//! Änderungen aus der App: prüfen, umbenennen, Beruf, Angaben einer Quelle.

use rusqlite::{Connection, OptionalExtension, params};

use crate::{Fehler, NeueQuelle, Projekt, Result};

fn leer_zu_none(text: Option<&str>) -> Option<String> {
    text.map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
}

pub(crate) fn quelle_aendern_in(conn: &Connection, id: i64, q: &NeueQuelle) -> Result<()> {
    let titel = q.titel.trim();
    if titel.is_empty() {
        return Err(Fehler::Ungueltig(
            tr!(
                "Der Titel darf nicht leer sein.",
                "The title must not be empty."
            )
            .into(),
        ));
    }
    conn.execute(
        "UPDATE sources SET titel = ?1, typ = ?2, signatur = ?3, archiv = ?4, von = ?5, bis = ?6, \
         bearbeitung = ?7 WHERE id = ?8",
        params![
            titel,
            leer_zu_none(q.typ.as_deref()),
            leer_zu_none(q.signatur.as_deref()),
            leer_zu_none(q.archiv.as_deref()),
            q.von,
            q.bis,
            leer_zu_none(q.bearbeitung.as_deref()),
            id
        ],
    )?;
    Ok(())
}

pub(crate) fn person_umbenennen_in(
    conn: &Connection,
    person: i64,
    vorname: &str,
    nachname: &str,
) -> Result<()> {
    let nachname = nachname.trim();
    if nachname.is_empty() {
        return Err(Fehler::Ungueltig(
            tr!(
                "Der Nachname darf nicht leer sein.",
                "The last name must not be empty."
            )
            .into(),
        ));
    }
    conn.execute(
        "UPDATE persons SET vorname = ?1, nachname = ?2 WHERE id = ?3",
        params![vorname.trim(), nachname, person],
    )?;
    Ok(())
}

impl Projekt {
    /// Ein Mensch hat die Fundstelle geprüft. Der Prüfgrund bleibt als Vermerk erhalten.
    pub fn als_geprueft(&mut self, fundstelle: i64) -> Result<()> {
        // Was eine KI dort gelesen hat, darf ein Mensch auch hier prüfen
        let nur_dort: bool = self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM lesepult_eintraege WHERE citation_id = ?1 AND ki_offen IS NOT 1)",
            [fundstelle],
            |r| r.get(0),
        )?;
        if nur_dort {
            return Err(Fehler::Ungueltig(
                tr!("Offenes aus dem Lesepult wird im Lesepult geklärt. Der Vermerk verschwindet dann \
                 von selbst.", "What is open from Lesepult is settled in Lesepult. The note then disappears by itself.")
                    .into(),
            ));
        }
        self.transaktion(|s| {
            s.tx.execute(
                "UPDATE citations SET status = 'ok' WHERE id = ?1",
                [fundstelle],
            )?;
            s.tx.execute(
                "UPDATE lesepult_eintraege SET ki_offen = 0, geprueft_hier = inhalt_summe \
                 WHERE citation_id = ?1",
                [fundstelle],
            )?;
            Ok(())
        })
    }

    /// Ändert Vor- und Nachnamen einer Person (wirkt auf alle ihre Nennungen).
    pub fn person_umbenennen(&mut self, person: i64, vorname: &str, nachname: &str) -> Result<()> {
        person_umbenennen_in(&self.conn, person, vorname, nachname)
    }

    /// Vor- und Nachname einer Person.
    pub fn person_name(&self, person: i64) -> Result<Option<(String, String)>> {
        Ok(self
            .conn
            .query_row(
                "SELECT vorname, nachname FROM persons WHERE id = ?1",
                [person],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }

    /// Setzt den Beruf einer Nennung; leer oder `None` löscht ihn.
    pub fn beruf_setzen(&mut self, ereignis: i64, beruf: Option<&str>) -> Result<()> {
        self.conn.execute(
            "UPDATE events SET beruf = ?1 WHERE id = ?2",
            params![leer_zu_none(beruf), ereignis],
        )?;
        Ok(())
    }

    /// Ersetzt die Angaben einer Quelle.
    pub fn quelle_aendern(&mut self, id: i64, q: &NeueQuelle) -> Result<()> {
        quelle_aendern_in(&self.conn, id, q)
    }
}

#[cfg(test)]
mod tests {
    use crate::ansicht::tests::beispiel;
    use crate::{Fehler, NeueQuelle};

    #[test]
    fn als_geprueft_setzt_status_und_behaelt_grund() {
        let mut b = beispiel();
        let id = b.projekt.pruef_ids(None).unwrap()[0];
        b.projekt.als_geprueft(id).unwrap();
        assert!(b.projekt.pruef_ids(None).unwrap().is_empty());
        let f = b.projekt.fundstelle(id).unwrap().unwrap();
        assert!(!f.status_pruefen);
        assert_eq!(f.pruefgruende, ["Datum ohne Person", "Gesamtwert"]);
    }

    #[test]
    fn person_umbenennen_wirkt_in_export() {
        let mut b = beispiel();
        let id = b.projekt.pruef_ids(None).unwrap()[0];
        let person = b.projekt.fundstelle(id).unwrap().unwrap().nennungen[0].person_id;
        b.projekt
            .person_umbenennen(person, " Jörg ", "Hofmann")
            .unwrap();
        let f = b.projekt.fundstelle(id).unwrap().unwrap();
        assert_eq!(f.nennungen[0].name(), "Jörg Hofmann");
        let json = crate::als_json(&b.projekt.exportieren("x").unwrap());
        assert!(json.contains("\"name\": \"Jörg Hofmann\""));
    }

    #[test]
    fn leerer_nachname_abgelehnt() {
        let mut b = beispiel();
        let id = b.projekt.pruef_ids(None).unwrap()[0];
        let person = b.projekt.fundstelle(id).unwrap().unwrap().nennungen[0].person_id;
        let r = b.projekt.person_umbenennen(person, "Georg", "  ");
        assert!(matches!(r, Err(Fehler::Ungueltig(_))));
        assert_eq!(
            b.projekt.fundstelle(id).unwrap().unwrap().nennungen[0].name(),
            "Georg Hofmann"
        );
    }

    #[test]
    fn beruf_setzen_und_loeschen() {
        let mut b = beispiel();
        let id = b.projekt.pruef_ids(None).unwrap()[0];
        let ereignis = b.projekt.fundstelle(id).unwrap().unwrap().nennungen[1].ereignis_id;
        b.projekt.beruf_setzen(ereignis, Some("Wirt")).unwrap();
        assert_eq!(
            b.projekt.fundstelle(id).unwrap().unwrap().nennungen[1]
                .beruf
                .as_deref(),
            Some("Wirt")
        );
        b.projekt.beruf_setzen(ereignis, Some("  ")).unwrap();
        assert_eq!(
            b.projekt.fundstelle(id).unwrap().unwrap().nennungen[1].beruf,
            None
        );
    }

    #[test]
    fn quelle_aendern() {
        let mut b = beispiel();
        let q = NeueQuelle {
            titel: "Brandkataster B VII 4 (Abschrift)".into(),
            signatur: Some("B VII 4".into()),
            von: Some(1817),
            bis: Some(1871),
            ..Default::default()
        };
        b.projekt.quelle_aendern(b.b4.0, &q).unwrap();
        let info = b.projekt.quellen_info().unwrap();
        assert_eq!(info[1].titel, "Brandkataster B VII 4 (Abschrift)");
        assert_eq!(info[1].archiv, None);
        let leer = NeueQuelle {
            titel: " ".into(),
            ..Default::default()
        };
        assert!(matches!(
            b.projekt.quelle_aendern(b.b4.0, &leer),
            Err(Fehler::Ungueltig(_))
        ));
    }
}
