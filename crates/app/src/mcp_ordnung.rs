//! Werkzeuge der KI-Anbindung für Prüfgründe, Regeln, Zählungen und das Lesepult: nachsehen, und
//! was `aendern` und `vorschlagen` daran ändern.

use std::path::Path;

use kern::lesepult::{self, Antwort as Lesepultantwort, Lage, Uebergabe};
use kern::{Bedeutung, KiPruefregel, Projekt, PruefRegel, VorschlagInhalt};
use serde_json::{Value, json};

use crate::mcp::{Antwort, kern_fehler, noetig, teil, text_angabe, zaehlung, zahl_angabe};
use crate::mcp_eintragen::{begruendung, durchgang, jahr, liste, nur_felder, text};

/// Was eine KI mit einem Prüfgrund tun darf, mit dem Namen in der Anbindung.
const LOESUNGEN: [(&str, PruefRegel, KiPruefregel); 4] = [
    (
        "bestaetigen",
        PruefRegel::DeutungBestaetigen,
        KiPruefregel::Bestaetigen,
    ),
    ("tauschen", PruefRegel::Tauschen, KiPruefregel::Tauschen),
    ("belassen", PruefRegel::Belassen, KiPruefregel::Belassen),
    (
        "genitiv_entfernen",
        PruefRegel::GenitivEntfernen,
        KiPruefregel::GenitivEntfernen,
    ),
];

/// Die Lösungen, die zu einer Art passen.
pub(crate) fn loesungen(art: &str) -> Vec<&'static str> {
    LOESUNGEN
        .iter()
        .filter(|(_, r, _)| r.passt_zu(art))
        .map(|(n, ..)| *n)
        .collect()
}

/// Zwei Zählungen nach Namen: die frühere, dann die spätere.
fn zwei_zaehlungen(p: &Projekt, a: &Value) -> Result<(i64, i64), String> {
    let l = liste(a, "zaehlungen")?;
    let [alt, neu] = l else {
        return Err(tr!(
            "„zaehlungen“ sind zwei Namen: die frühere, dann die spätere Zählung.",
            "“zaehlungen” are two names: the earlier, then the later numbering."
        )
        .into());
    };
    let id = |v: &Value| noetig(zaehlung(p, &json!({"zaehlung": v}))?, "zaehlungen");
    match (id(alt)?, id(neu)?) {
        (x, y) if x == y => Err(tr!(
            "Das ist zweimal dieselbe Zählung.",
            "That is the same numbering twice."
        )
        .into()),
        paar => Ok(paar),
    }
}

fn haus(p: &Projekt, v: &Value) -> Result<i64, String> {
    nur_felder(v, &["nummer", "zaehlung"])?;
    let nr = match v.get("nummer") {
        Some(Value::Number(n)) => n.to_string(),
        _ => noetig(text_angabe(v, "nummer")?, "nummer")?.to_owned(),
    };
    let nr = kern::hausnummer::normalisieren(&nr).unwrap_or(nr);
    let z = noetig(zaehlung(p, v)?, "zaehlung")?;
    p.haus_id(z, &nr).map_err(kern_fehler)?.ok_or_else(|| {
        trf!(
            "Kein Haus „{nr}“ in dieser Zählung.",
            "No house “{nr}” in this numbering."
        )
    })
}

/// Das Lesepult-Projekt, wie lesepult_lesen es nennt.
fn lesepult_projekt(p: &Projekt, a: &Value) -> Result<String, String> {
    let k = noetig(text_angabe(a, "lesepult")?, "lesepult")?;
    p.lesepult_projekte()
        .map_err(kern_fehler)?
        .into_iter()
        .find(|l| l.herkunft == k)
        .map(|l| l.herkunft)
        .ok_or_else(|| {
            trf!(
                "Aus dem Lesepult-Projekt „{k}“ ist hier nichts. Kennungen nennt lesepult_lesen.", "There is nothing here from the Lesepult project “{k}”. lesepult_lesen gives the identifiers."
            )
        })
}

/// Eine Antwort als kurzes Wort, das die KI zurückgibt.
fn antwort_wort(a: &Lesepultantwort) -> String {
    let nr = |was: &str, id: &Option<i64>| match id {
        Some(id) => format!("{was}:{id}"),
        None => format!("{was}:neu"),
    };
    match a {
        Lesepultantwort::Hier => "hier".into(),
        Lesepultantwort::Lesepult => "lesepult".into(),
        Lesepultantwort::Zaehlung(id) => nr("zaehlung", id),
        Lesepultantwort::Quelle(id) => nr("quelle", id),
        Lesepultantwort::Person(id) => nr("person", &Some(*id)),
    }
}

/// `None`, wenn die Art nicht hierher gehört.
pub(crate) fn inhalt(
    p: &Projekt,
    art: &str,
    a: &Value,
    neu: &Value,
) -> Result<Option<VorschlagInhalt>, String> {
    Ok(Some(match art {
        "prueffaelle" => {
            let pruefart = noetig(text_angabe(a, "pruefart")?, "pruefart")?;
            let einzelheit = text_angabe(a, "einzelheit")?;
            let name = noetig(text_angabe(a, "loesung")?, "loesung")?;
            let passend = loesungen(pruefart);
            let regel = LOESUNGEN
                .iter()
                .find(|(n, ..)| *n == name && passend.contains(n))
                .ok_or_else(|| match passend.is_empty() {
                    true => trf!(
                        "„{pruefart}“ kann nur der Nutzer erledigen.",
                        "Only the user can settle “{pruefart}”."
                    ),
                    false => trf!(
                        "„{name}“ passt nicht zu „{pruefart}“. Möglich: {}.",
                        "“{name}” does not fit “{pruefart}”. Possible: {}.",
                        passend.join(", ")
                    ),
                })?
                .2;
            let offen: Vec<i64> = p
                .pruef_faelle(pruefart, einzelheit, zahl_angabe(a, "quelle")?)
                .map_err(kern_fehler)?
                .iter()
                .map(|f| f.id)
                .collect();
            let genannt = liste(a, "fundstellen")?;
            let mut fundstellen = Vec::new();
            for v in genannt {
                let id = v.as_i64().ok_or(tr!(
                    "„fundstellen“ sind Nummern von Fundstellen.",
                    "“fundstellen” are numbers of source entries."
                ))?;
                if !offen.contains(&id) {
                    return Err(trf!(
                        "Bei Fundstelle {id} ist „{pruefart}“ nicht offen. Es wurde nichts geändert.",
                        "“{pruefart}” is not open for source entry {id}. Nothing was changed."
                    ));
                }
                fundstellen.push(id);
            }
            if genannt.is_empty() {
                fundstellen = offen;
            }
            if fundstellen.is_empty() {
                return Err(trf!(
                    "Zu „{pruefart}“ ist dort nichts offen.",
                    "Nothing is open there for “{pruefart}”."
                ));
            }
            VorschlagInhalt::Prueffaelle {
                pruefart: pruefart.into(),
                einzelheit: einzelheit.map(str::to_owned),
                regel,
                fundstellen,
            }
        }
        "regel_speichern" => {
            nur_felder(neu, &["muster", "bedeutung"])?;
            let regel = zahl_angabe(a, "regel")?;
            let bisher = match regel {
                None => None,
                Some(id) => Some(eine_regel(p, id)?),
            };
            let oder = |name: &str, alt: Option<String>| -> Result<String, String> {
                match text_angabe(neu, name)? {
                    Some(t) => Ok(t.to_owned()),
                    None => noetig(alt, &format!("neu.{name}")),
                }
            };
            let (muster, bedeutung) = bisher
                .map(|r| (r.muster, r.bedeutung.als_text().to_owned()))
                .unzip();
            VorschlagInhalt::RegelSpeichern {
                regel,
                muster: oder("muster", muster)?,
                bedeutung: oder("bedeutung", bedeutung)?,
            }
        }
        "regel_loeschen" => {
            let id = noetig(zahl_angabe(a, "regel")?, "regel")?;
            VorschlagInhalt::RegelLoeschen {
                regel: eine_regel(p, id)?.id,
            }
        }
        "zaehlung_anlegen" => {
            nur_felder(neu, &["name", "von", "bis"])?;
            VorschlagInhalt::ZaehlungAnlegen {
                name: noetig(text_angabe(neu, "name")?, "neu.name")?.to_owned(),
                von: jahr(neu, "von")?,
                bis: jahr(neu, "bis")?,
            }
        }
        "zuordnungen_suchen" => {
            let (alt, neu) = zwei_zaehlungen(p, a)?;
            VorschlagInhalt::ZuordnungenSuchen { alt, neu }
        }
        "zuordnungen_bestaetigen" => {
            let (alt, neu) = zwei_zaehlungen(p, a)?;
            VorschlagInhalt::ZuordnungenBestaetigen { alt, neu }
        }
        "zuordnung_setzen" => {
            let [frueher, spaeter] = liste(a, "haeuser")? else {
                return Err(tr!(
                    "„haeuser“ sind zwei Häuser: das frühere, dann das spätere.",
                    "“haeuser” are two houses: the earlier, then the later."
                )
                .into());
            };
            let stand = noetig(text_angabe(a, "stand")?, "stand")?;
            if !STAENDE.contains(&stand) {
                return Err(trf!(
                    "Den Stand „{stand}“ gibt es nicht: {}.",
                    "There is no status “{stand}”: {}.",
                    STAENDE.join(", ")
                ));
            }
            VorschlagInhalt::ZuordnungSetzen {
                haus: haus(p, frueher)?,
                ziel: haus(p, spaeter)?,
                stand: stand.into(),
            }
        }
        "lesepult_antwort" => {
            let id = noetig(zahl_angabe(a, "frage")?, "frage")?;
            let f = p
                .lesepult_fragen()
                .map_err(kern_fehler)?
                .into_iter()
                .find(|f| f.id == id)
                .ok_or_else(|| {
                    trf!(
                        "Die Frage {id} ist nicht offen.",
                        "Question {id} is not open."
                    )
                })?;
            let wort = text(a, "antwort")?;
            let antwort = f
                .antworten
                .iter()
                .map(|(x, _)| x)
                .find(|x| antwort_wort(x) == wort)
                .ok_or_else(|| {
                    let l: Vec<String> = f.antworten.iter().map(|x| antwort_wort(&x.0)).collect();
                    trf!(
                        "Auf Frage {id} geht nur: {}.",
                        "Question {id} accepts only: {}.",
                        l.join(", ")
                    )
                })?;
            VorschlagInhalt::LesepultAntwort {
                frage: id,
                antwort: antwort.clone(),
            }
        }
        "lesepult_schalter" => VorschlagInhalt::LesepultSchalter {
            herkunft: lesepult_projekt(p, a)?,
            an: a.get("an").and_then(Value::as_bool).ok_or(tr!(
                "Die Angabe „an“ muss true oder false sein.",
                "“an” must be true or false."
            ))?,
        },
        "lesepult_entfernen" => VorschlagInhalt::LesepultEntfernen {
            herkunft: lesepult_projekt(p, a)?,
        },
        _ => return Ok(None),
    }))
}

const STAENDE: [&str; 3] = ["sicher", "abgelehnt", "vorschlag"];

/// Namen und Erklärung der Arten hier, für die Beschreibung von `aendern`.
pub(crate) const ARTEN: [&str; 10] = [
    "prueffaelle",
    "regel_speichern",
    "regel_loeschen",
    "zaehlung_anlegen",
    "zuordnungen_suchen",
    "zuordnungen_bestaetigen",
    "zuordnung_setzen",
    "lesepult_antwort",
    "lesepult_schalter",
    "lesepult_entfernen",
];
pub(crate) const ARTEN_TEXT: &str = " prueffaelle: pruefart, loesung und auf Wunsch einzelheit, quelle, fundstellen (sonst alle); beides nennt pruefstellen. Der Grund ist erledigt, geprüft hat es erst der Nutzer. regel_speichern: neu mit muster und bedeutung, zum Ändern mit regel. regel_loeschen: regel. Regeln gelten beim Importieren von Tabellen. zaehlung_anlegen: neu mit name, von, bis. zuordnungen_suchen: zaehlungen; sucht dieselben Häuser, jedes Paar bleibt zu bestätigen. zuordnungen_bestaetigen: zaehlungen, alle offenen Paare auf einmal; vorher zuordnungen_lesen. zuordnung_setzen: haeuser und stand. lesepult_antwort: frage und antwort aus lesepult_lesen. lesepult_schalter: lesepult und an, ob neue Übergaben von selbst übernommen werden. lesepult_entfernen: lesepult, nimmt alles daraus wieder weg, immer nur ein Vorschlag.";

/// Die Felder dazu.
pub(crate) fn felder() -> Value {
    json!({
        "pruefart": {"type": "string", "description": "Art des Prüfgrunds aus pruefstellen"},
        "einzelheit": {"type": "string", "description": "Nur Fälle mit dieser Einzelheit aus pruefstellen"},
        "loesung": {"type": "string", "enum": LOESUNGEN.map(|l| l.0), "description": "bestaetigen: so stimmt es. tauschen: Vor- und Nachname. belassen: Name bleibt. genitiv_entfernen: „Reins“ wird „Rein“"},
        "fundstellen": {"type": "array", "items": {"type": "integer"}, "description": "Nur diese Fundstellen"},
        "regel": {"type": "integer", "description": "Nummer aus regeln_lesen"},
        "zaehlungen": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "string"}, "description": "Namen zweier Zählungen: die frühere, dann die spätere"},
        "haeuser": {
            "type": "array", "minItems": 2, "maxItems": 2,
            "items": {
                "type": "object", "required": ["nummer", "zaehlung"], "additionalProperties": false,
                "properties": {"nummer": {"type": "string"}, "zaehlung": {"type": "string"}},
            },
            "description": "Zwei Häuser: das frühere, dann das spätere",
        },
        "stand": {"type": "string", "enum": STAENDE, "description": "sicher: dasselbe Haus. abgelehnt: nicht dasselbe. vorschlag: wieder offen"},
        "frage": {"type": "integer", "description": "Nummer der Frage aus lesepult_lesen"},
        "antwort": {"type": "string", "description": "Eine der Antworten, die lesepult_lesen zu der Frage nennt"},
        "lesepult": {"type": "string", "description": "Kennung des Lesepult-Projekts aus lesepult_lesen"},
        "an": {"type": "boolean", "description": "Übergaben von selbst übernehmen"},
    })
}

/// Was in `neu` dazukommt.
pub(crate) fn felder_neu() -> Value {
    json!({
        "muster": {"type": "string", "description": "Wort oder Zeile, auf die die Regel passt, wie in regeln_lesen"},
        "bedeutung": {"type": "string", "enum": Bedeutung::ALLE.map(Bedeutung::als_text)},
    })
}

fn eine_regel(p: &Projekt, id: i64) -> Result<kern::Zuordnungsregel, String> {
    p.zuordnungsregeln()
        .map_err(kern_fehler)?
        .0
        .into_iter()
        .find(|r| r.id == id)
        .ok_or_else(|| {
            trf!(
                "Keine Regel mit der Nummer {id}.",
                "No rule with the number {id}."
            )
        })
}

pub(crate) fn regeln_lesen(p: &Projekt) -> Antwort {
    let l: Vec<Value> = p
        .zuordnungsregeln()
        .map_err(kern_fehler)?
        .0
        .iter()
        .map(|r| json!({"regel": r.id, "muster": r.muster, "bedeutung": r.bedeutung.als_text()}))
        .collect();
    Ok(json!({"regeln": l}))
}

pub(crate) fn zuordnungen_lesen(p: &Projekt, a: &Value) -> Antwort {
    let (alt, neu) = zwei_zaehlungen(p, a)?;
    let stand = text_angabe(a, "stand")?;
    let mut l = p.zuordnungen_zwischen(alt, neu).map_err(kern_fehler)?;
    l.retain(|z| stand.is_none_or(|s| z.status.als_text() == s));
    teil(a, "zuordnungen", &l, |z| {
        json!({
            "zuordnung": z.id, "frueher": z.alt, "spaeter": z.neu,
            "stand": z.status.als_text(), "begruendung": z.begruendung,
        })
    })
    .map(Value::Object)
}

fn dateiname(pfad: &Path) -> String {
    pfad.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Ob die KI diese Übergabe einlesen darf; sonst, warum nicht.
fn hindernis(l: Lage) -> Option<&'static str> {
    match l {
        Lage::Neu { ziel_passt: true } | Lage::Uebernehmen { .. } => None,
        Lage::Unveraendert => Some("schon eingelesen"),
        Lage::Neu { .. } => Some("nennt kein Ziel; ob sie hierher gehört, entscheidet der Nutzer"),
        Lage::AnderesZiel => Some("für ein anderes Projekt bestimmt"),
        Lage::NichtNeuer => Some("nicht neuer als das Eingelesene; das entscheidet der Nutzer"),
        Lage::Rueckgabe | Lage::FremdeAusleihe => Some("das entscheidet der Nutzer"),
    }
}

fn uebergabe(p: &Projekt, pfad: &Path) -> Value {
    let datei = dateiname(pfad);
    let gelesen = lesepult::lesen(pfad)
        .map_err(|e| e.to_string())
        .and_then(|u| {
            let lage = p.lesepult_lage(&u).map_err(kern_fehler)?;
            let v = p.lesepult_vorschau(&u).map_err(kern_fehler)?;
            Ok((u, lage, v))
        });
    let (u, lage, v) = match gelesen {
        Ok(x) => x,
        Err(e) => return json!({"datei": datei, "geht_nicht": e}),
    };
    let offen = (lage != Lage::Unveraendert).then(|| {
        json!({
            "eintraege": v.eintraege, "personen": v.nennungen, "haus_vermutet": v.haus_vermutet,
            "offen_im_lesepult": v.offen,
            "baende": v.baende.iter().map(|b| json!({
                "band": b.band, "von": b.von, "bis": b.bis, "eintraege": b.eintraege,
            })).collect::<Vec<_>>(),
            "zaehlungen": v.zaehlungen.iter().map(|z| json!({
                "name": z.name, "gibt_es_hier": z.vorschlag.is_some(),
            })).collect::<Vec<_>>(),
        })
    });
    json!({
        "datei": datei, "titel": u.titel(), "erzeugt": u.erzeugt, "inhalt": offen,
        "zum_ersten_mal": matches!(lage, Lage::Neu { .. }).then_some(true),
        "geht_nicht": hindernis(lage),
    })
}

pub(crate) fn lesepult_lesen(p: &Projekt, projektdatei: &Path, a: &Value) -> Antwort {
    let projekte: Vec<Value> = p
        .lesepult_projekte()
        .map_err(kern_fehler)?
        .iter()
        .map(|l| {
            json!({
                "lesepult": l.herkunft, "titel": l.titel, "eingelesen": l.eingelesen,
                "uebernimmt_von_selbst": l.automatisch, "fundstellen": l.fundstellen,
                "offene_fragen": l.fragen,
            })
        })
        .collect();
    let dateien: Vec<Value> = lesepult::uebergabedateien(projektdatei)
        .iter()
        .map(|d| uebergabe(p, d))
        .collect();
    let fragen = p.lesepult_fragen().map_err(kern_fehler)?;
    let mut m = teil(a, "fragen", &fragen, |f| {
        json!({
            "frage": f.id, "aus": f.projekt, "worum": f.ueberschrift, "erklaerung": f.erklaerung,
            "staende": f.staende.iter().map(|(wo, was)| json!({"wo": wo, "was": was}))
                .collect::<Vec<_>>(),
            "fundstelle": f.fundstelle,
            "antworten": f.antworten.iter()
                .map(|(x, t)| json!({"antwort": antwort_wort(x), "heisst": t}))
                .collect::<Vec<_>>(),
        })
    })?;
    m.insert("projekte".into(), json!(projekte));
    m.insert("uebergaben".into(), json!(dateien));
    Ok(Value::Object(m))
}

/// Nur eine Übergabe, die das Lesepult neben diese Projektdatei gelegt hat.
fn gewaehlte(projektdatei: &Path, a: &Value) -> Result<Uebergabe, String> {
    let name = noetig(text_angabe(a, "datei")?, "datei")?;
    let da = lesepult::uebergabedateien(projektdatei);
    let pfad = da.iter().find(|d| dateiname(d) == name).ok_or_else(|| {
        trf!(
            "Keine Übergabe „{name}“. Die vorhandenen nennt lesepult_lesen.",
            "No handover “{name}”. lesepult_lesen lists the available ones."
        )
    })?;
    lesepult::lesen(pfad).map_err(|e| e.to_string())
}

pub(crate) fn lesepult_einlesen(p: &mut Projekt, projektdatei: &Path, a: &Value) -> Antwort {
    let (d, grund) = (durchgang(a)?, begruendung(a)?);
    let u = gewaehlte(projektdatei, a)?;
    let neu = matches!(p.lesepult_lage(&u).map_err(kern_fehler)?, Lage::Neu { .. });
    let mut z = p.lesepult_vorschau(&u).map_err(kern_fehler)?.zuordnung();
    for v in liste(a, "zaehlungen")? {
        nur_felder(v, &["name", "ist"])?;
        let name = text(v, "name")?;
        let ziel = z.zaehlungen.get_mut(&name).ok_or_else(|| {
            trf!(
                "Die Zählung „{name}“ kommt in der Übergabe nicht vor.",
                "The numbering “{name}” does not occur in the handover."
            )
        })?;
        *ziel = zaehlung(p, &json!({"zaehlung": v.get("ist")}))?;
    }
    for v in liste(a, "baende")? {
        nur_felder(v, &["band", "quelle"])?;
        let band = text(v, "band")?;
        let quelle = zahl_angabe(v, "quelle")?;
        if let Some(id) = quelle
            && !p
                .quellen_info()
                .map_err(kern_fehler)?
                .iter()
                .any(|q| q.id == id)
        {
            return Err(trf!(
                "Keine Quelle mit der Nummer {id}.",
                "No source with the number {id}."
            ));
        }
        *z.baende.get_mut(&band).ok_or_else(|| {
            trf!(
                "Den Band „{band}“ gibt es in der Übergabe nicht.",
                "There is no volume “{band}” in the handover."
            )
        })? = quelle;
    }
    if !neu && (a.get("zaehlungen").is_some() || a.get("baende").is_some()) {
        return Err(tr!(
            "Zählungen und Bände stehen seit dem ersten Einlesen fest. Ohne sie einlesen.",
            "Numberings and volumes are fixed since the first time. Read in without them."
        )
        .into());
    }
    let (id, b) = p
        .ki_lesepult_uebernehmen(d, &u, neu.then_some(&z), grund)
        .map_err(kern_fehler)?;
    Ok(json!({
        "aenderung": id, "neue_eintraege": b.neu, "geaenderte_eintraege": b.geaendert,
        "offene_fragen": b.fragen,
    }))
}
