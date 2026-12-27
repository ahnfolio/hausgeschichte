//! Einträge als neue Quelle mit ihren Fundstellen ins Projekt schreiben.

use std::collections::HashSet;

use kern::{Fehler, NeueFundstelle, NeuePerson, NeueQuelle, NeuesEreignis, Projekt};

use crate::eintraege::Eintrag;

/// Was gespeichert wurde.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Zaehler {
    /// Kennung der neuen Quelle.
    pub quelle: i64,
    pub fundstellen: u64,
    pub pruefen: u64,
    pub haeuser: u64,
    pub personen: u64,
    /// Gebäudezeilen (eine Neuschätzung zählt eigens).
    pub gebaeude: u64,
}

/// Typ der Quelle, wenn sie keinen hat.
pub const QUELLENTYP: &str = "Tabelle";

/// Legt die Quelle an und schreibt alle Einträge in einer Transaktion. Ohne `zaehlung`
/// kommen die Häuser in die erste Zählung des Projekts.
pub fn speichern(
    projekt: &mut Projekt,
    quelle: &NeueQuelle,
    zaehlung: Option<i64>,
    eintraege: &[Eintrag],
) -> kern::Result<Zaehler> {
    if quelle.titel.trim().is_empty() {
        return Err(Fehler::Ungueltig(
            tr!(
                "Bitte der Quelle einen Titel geben.",
                "Please give the source a title."
            )
            .into(),
        ));
    }
    if eintraege.is_empty() {
        return Err(Fehler::Ungueltig(
            tr!(
                "Die Tabelle ergibt keine Einträge.",
                "The table does not contain any entries."
            )
            .into(),
        ));
    }
    let quelle = NeueQuelle {
        titel: quelle.titel.trim().to_string(),
        typ: quelle.typ.clone().or_else(|| Some(QUELLENTYP.into())),
        ..quelle.clone()
    };
    projekt.transaktion(|s| {
        let q = s.quelle_anlegen(&quelle)?;
        if let Some(z) = zaehlung {
            s.quelle_in_zaehlung(q, z)?;
        }
        let zaehlung = s.quelle_zaehlung(q)?;
        let mut z = Zaehler {
            quelle: q.0,
            ..Default::default()
        };
        let mut haeuser = HashSet::new();
        let mut personen = HashSet::new();
        for e in eintraege {
            let haus = match &e.haus {
                Some(nr) => Some(s.haus_in(zaehlung, nr)?),
                None => None,
            };
            if let Some(h) = haus {
                haeuser.insert(h.0);
            }
            let f = s.fundstelle_anlegen(&NeueFundstelle {
                quelle: q,
                haus,
                angabe: e.stelle.clone(),
                originaltext: Some(e.original.clone()),
                zeilen: Some(e.zeilen),
                pruefgruende: e.pruefgruende.clone(),
                lage: None,
                bemerkung: e.bemerkung.clone(),
            })?;
            z.fundstellen += 1;
            if !e.pruefgruende.is_empty() {
                z.pruefen += 1;
            }
            for (i, n) in e.nennungen.iter().enumerate() {
                let neu = NeuePerson {
                    vorname: n.vorname.clone(),
                    nachname: n.nachname.clone(),
                    // „sen.“ und „jun.“ trennen gleichnamige Personen im Haus
                    zusatz: n.zusatz.clone(),
                    ..Default::default()
                };
                let p = match haus {
                    Some(h) => s.person_im_haus(h, &neu)?,
                    None => s.person_anlegen(&neu)?,
                };
                personen.insert(p.0);
                s.ereignis_anlegen(
                    &NeuesEreignis {
                        person: p,
                        haus,
                        typ: n.rolle.clone(),
                        jahr: n.jahr,
                        datum_text: n.datum_text.clone(),
                        datum: n.datum.clone(),
                        reihenfolge: Some(i as u32 + 1),
                        name_original: Some(n.name_original.clone()),
                        beruf: n.beruf.clone(),
                        zusatz: n.zusatz.clone(),
                        notizen: None,
                        folge: n.folge,
                    },
                    f,
                )?;
            }
            z.gebaeude += s.gebaeude_erfassen(f, haus, &e.gebaeude)?;
        }
        z.haeuser = haeuser.len() as u64;
        z.personen = personen.len() as u64;
        Ok(z)
    })
}
