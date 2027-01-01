//! Werkzeuge der KI-Anbindung, die schreiben: eintragen, berichtigen, ändern, vorschlagen. Jeder Aufruf
//! prüft neu, ob das Projekt dafür freigegeben ist (siehe `freigabe`).

use kern::{
    ErfassteNennung, ErfasstesGebaeude, Erfassung, Folge, KiErgebnis, KiFundstelle, NeueQuelle,
    Projekt, VorschlagInhalt,
};
use serde_json::{Value, json};

use crate::mcp::{
    Antwort, Quellen, kern_fehler, noetig, pfad_von, text_angabe, zaehlung, zahl_angabe,
};
use crate::{freigabe, mcp_ordnung};

/// Öffnet das Projekt zum Schreiben, wenn es freigegeben ist.
pub(crate) fn oeffnen(q: &Quellen, a: &Value) -> Result<Projekt, String> {
    let (name, pfad) = pfad_von(q, a)?;
    if !freigabe::erlaubt(q.zuletzt.as_deref(), &pfad) {
        return Err(trf!(
            "In „{name}“ darf eine KI nur lesen. Der Nutzer kann das Eintragen in Hausgeschichte \
             einschalten: Prüfen › Von KI.",
            "In “{name}” an AI may only read. The user can allow entering in Hausgeschichte: \
             Review › From AI."
        ));
    }
    Projekt::oeffnen_ohne_umstellung(&pfad).map_err(kern_fehler)
}

pub(crate) fn durchgang(a: &Value) -> Result<i64, String> {
    noetig(zahl_angabe(a, "durchgang")?, "durchgang")
}

/// Ein verschriebener Feldname darf nichts verschlucken.
pub(crate) fn nur_felder(v: &Value, erlaubt: &[&str]) -> Result<(), String> {
    let m = v.as_object().ok_or(tr!(
        "Hier wird ein Objekt mit Feldern erwartet.",
        "An object with fields is expected here."
    ))?;
    match m.keys().find(|k| !erlaubt.contains(&k.as_str())) {
        Some(k) => Err(trf!(
            "Das Feld „{k}“ gibt es nicht. Möglich: {}.",
            "There is no field “{k}”. Possible: {}.",
            erlaubt.join(", ")
        )),
        None => Ok(()),
    }
}

pub(crate) fn text(v: &Value, name: &str) -> Result<String, String> {
    Ok(text_angabe(v, name)?.unwrap_or_default().to_owned())
}

/// Hausnummern kommen auch als Zahl.
fn haus(v: &Value) -> Result<String, String> {
    match v.get("haus") {
        Some(Value::Number(n)) => Ok(n.to_string()),
        _ => text(v, "haus"),
    }
}

pub(crate) fn liste<'a>(v: &'a Value, name: &str) -> Result<&'a [Value], String> {
    match v.get(name) {
        None | Some(Value::Null) => Ok(&[]),
        Some(Value::Array(l)) => Ok(l),
        Some(_) => Err(trf!(
            "Die Angabe „{name}“ muss eine Liste sein.",
            "“{name}” must be a list."
        )),
    }
}

pub(crate) fn jahr(v: &Value, name: &str) -> Result<Option<i32>, String> {
    match zahl_angabe(v, name)? {
        None => Ok(None),
        Some(j @ 500..=2100) => Ok(Some(j as i32)),
        Some(j) => Err(trf!("{j} ist keine Jahreszahl.", "{j} is not a year.")),
    }
}

fn nennung(v: &Value) -> Result<ErfassteNennung, String> {
    nur_felder(
        v,
        &[
            "nennung", "rolle", "vorname", "nachname", "beruf", "zusatz", "jahr", "folge",
        ],
    )?;
    let nachname = text(v, "nachname")?;
    if nachname.is_empty() {
        return Err(tr!(
            "Bei einer Person fehlt der Nachname.",
            "One person has no last name."
        )
        .into());
    }
    Ok(ErfassteNennung {
        ereignis: zahl_angabe(v, "nennung")?,
        rolle: text(v, "rolle")?,
        vorname: text(v, "vorname")?,
        nachname,
        beruf: text(v, "beruf")?,
        zusatz: text(v, "zusatz")?,
        jahr: jahr(v, "jahr")?,
        folge: match text_angabe(v, "folge")? {
            None => None,
            Some("gemeinsam") => Some(Folge::Gemeinsam),
            Some("nachfolger") => Some(Folge::Nachfolger),
            Some(f) => {
                return Err(trf!(
                    "„{f}“ ist keine Folge: gemeinsam oder nachfolger.",
                    "“{f}” is not a folge: gemeinsam or nachfolger."
                ));
            }
        },
    })
}

fn gebaeude(v: &Value) -> Result<ErfasstesGebaeude, String> {
    nur_felder(v, &["art", "wert", "wert_neu", "datum", "bemerkung"])?;
    let wert = |name: &str| match v.get(name) {
        Some(Value::Number(n)) => Ok(n.to_string()),
        _ => text(v, name),
    };
    Ok(ErfasstesGebaeude {
        art: noetig(text_angabe(v, "art")?, "art")?.to_owned(),
        wert: wert("wert")?,
        wert_neu: wert("wert_neu")?,
        datum: wert("datum")?,
        bemerkung: text(v, "bemerkung")?,
        ..Default::default()
    })
}

fn alle<T>(l: &[Value], f: impl Fn(&Value) -> Result<T, String>) -> Result<Vec<T>, String> {
    l.iter().map(f).collect()
}

const FELDER: &[&str] = &[
    "angabe",
    "haus",
    "wortlaut",
    "bemerkung",
    "personen",
    "gebaeude",
    "unsicher",
];

fn fundstelle(quelle: i64, v: &Value) -> Result<KiFundstelle, String> {
    nur_felder(v, FELDER)?;
    let nennungen = alle(liste(v, "personen")?, |n| {
        if n.get("nennung").is_some() {
            return Err(tr!(
                "„nennung“ gibt es nur beim Ändern und Vorschlagen.",
                "“nennung” exists only when changing and suggesting."
            )
            .into());
        }
        nennung(n)
    })?;
    Ok(KiFundstelle {
        erfassung: Erfassung {
            quelle,
            angabe: noetig(text_angabe(v, "angabe")?, "angabe")?.to_owned(),
            haus: haus(v)?,
            originaltext: noetig(text_angabe(v, "wortlaut")?, "wortlaut")?.to_owned(),
            bemerkung: text(v, "bemerkung")?,
            nennungen,
            gebaeude: alle(liste(v, "gebaeude")?, gebaeude)?,
        },
        unsicher: alle(liste(v, "unsicher")?, |u| {
            u.as_str().map(str::to_owned).ok_or_else(|| {
                tr!(
                    "„unsicher“ ist eine Liste von Texten.",
                    "“unsicher” is a list of texts."
                )
                .into()
            })
        })?,
    })
}

/// Antwort zu einer eingetragenen Fundstelle, damit die KI Auffälliges gleich sieht.
fn bericht(p: &Projekt, e: &kern::Eingetragen) -> Antwort {
    let personen: Vec<Value> = p
        .fundstelle(e.fundstelle)
        .map_err(kern_fehler)?
        .map(|f| f.nennungen)
        .unwrap_or_default()
        .iter()
        .map(|n| json!({"person": n.person_id, "name": n.name()}))
        .collect();
    Ok(json!({
        "fundstelle": e.fundstelle,
        "schon_vorhanden": e.schon_vorhanden.then_some(true),
        "haus_neu": e.haus_neu.then_some(true),
        "person_nicht_eindeutig": Some(&e.unklar).filter(|u| !u.is_empty()),
        "personen": personen,
    }))
}

pub(crate) fn beginnen(p: &mut Projekt, q: &Quellen, a: &Value) -> Antwort {
    let text = noetig(text_angabe(a, "beschreibung")?, "beschreibung")?;
    let id = p
        .durchgang_beginnen(&q.programm.borrow(), text)
        .map_err(kern_fehler)?;
    Ok(json!({"durchgang": id}))
}

pub(crate) fn angaben(v: &Value) -> Result<NeueQuelle, String> {
    Ok(NeueQuelle {
        titel: text(v, "titel")?,
        typ: text_angabe(v, "art_der_quelle")?.map(str::to_owned),
        signatur: text_angabe(v, "signatur")?.map(str::to_owned),
        archiv: text_angabe(v, "archiv")?.map(str::to_owned),
        von: jahr(v, "von")?,
        bis: jahr(v, "bis")?,
        bearbeitung: text_angabe(v, "bearbeitung")?.map(str::to_owned),
    })
}

pub(crate) fn quelle_eintragen(p: &mut Projekt, a: &Value) -> Antwort {
    let d = durchgang(a)?;
    noetig(text_angabe(a, "titel")?, "titel")?;
    let z = zaehlung(p, a)?;
    let id = p
        .ki_quelle_eintragen(d, &angaben(a)?, z)
        .map_err(kern_fehler)?;
    Ok(json!({"quelle": id}))
}

pub(crate) fn fundstellen_eintragen(p: &mut Projekt, a: &Value) -> Antwort {
    let d = durchgang(a)?;
    let quelle = noetig(zahl_angabe(a, "quelle")?, "quelle")?;
    let roh = liste(a, "fundstellen")?;
    let mut neu = Vec::new();
    for (i, v) in roh.iter().enumerate() {
        neu.push(fundstelle(quelle, v).map_err(|e| {
            trf!(
                "Fundstelle {} von {}: {e} Es wurde keine eingetragen.",
                "Source entry {} of {}: {e} None were entered.",
                i + 1,
                roh.len()
            )
        })?);
    }
    let aus = p.ki_fundstellen_eintragen(d, &neu).map_err(kern_fehler)?;
    let berichte: Vec<Value> = aus
        .iter()
        .map(|e| bericht(p, e))
        .collect::<Result<_, _>>()?;
    Ok(json!({
        "eingetragen": aus.iter().filter(|e| !e.schon_vorhanden).count(),
        "fundstellen": berichte,
    }))
}

pub(crate) fn berichtigen(p: &mut Projekt, a: &Value) -> Antwort {
    let d = durchgang(a)?;
    let id = noetig(zahl_angabe(a, "fundstelle")?, "fundstelle")?;
    let quelle = p
        .fundstelle(id)
        .map_err(kern_fehler)?
        .ok_or_else(|| {
            trf!(
                "Keine Fundstelle mit der Nummer {id}.",
                "No source entry with the number {id}."
            )
        })?
        .quelle_id;
    let neu = fundstelle(quelle, a.get("neu").unwrap_or(&Value::Null))?;
    let e = p
        .ki_fundstelle_berichtigen(d, id, &neu)
        .map_err(kern_fehler)?;
    bericht(p, &e)
}

pub(crate) fn durchgang_lesen(p: &Projekt, a: &Value) -> Antwort {
    let kurz = |d: &kern::Durchgang| {
        json!({
            "durchgang": d.id,
            "programm": d.programm,
            "beschreibung": d.beschreibung,
            "begonnen": d.begonnen,
            "zurueckgenommen": d.zurueckgenommen,
            "quellen": d.quellen,
            "fundstellen": d.fundstellen,
            "davon_von_menschen_geprueft": d.fundstellen - d.offen,
            "aenderungen": d.aenderungen,
            "davon_aenderungen_ungeprueft": d.aenderungen_offen,
            "vorschlaege_offen": d.vorschlaege_offen,
        })
    };
    let Some(id) = zahl_angabe(a, "durchgang")? else {
        let l = p.durchgaenge().map_err(kern_fehler)?;
        return Ok(json!({"durchgaenge": l.iter().map(kurz).collect::<Vec<_>>()}));
    };
    let d = p
        .durchgang(id)
        .map_err(kern_fehler)?
        .ok_or_else(|| trf!("Durchgang {id} gibt es nicht.", "There is no pass {id}."))?;
    let mut v = kurz(&d);
    v["offene_fundstellen"] = json!(p.durchgang_offene(id).map_err(kern_fehler)?);
    v["ungepruefte_aenderungen"] = p
        .ki_aenderungen()
        .map_err(kern_fehler)?
        .iter()
        .filter(|x| x.durchgang == id)
        .map(|x| json!({"aenderung": x.id, "was": x.titel, "begruendung": x.grund}))
        .collect();
    Ok(v)
}

/// Was sich am Vorhandenen ändern soll, für `aendern` und `vorschlagen`.
fn inhalt(p: &Projekt, a: &Value) -> Result<VorschlagInhalt, String> {
    let nummer = |name: &str| noetig(zahl_angabe(a, name)?, name);
    let kennung = |id: i64| {
        p.kennung_der_person(id)
            .map_err(kern_fehler)?
            .ok_or_else(|| {
                trf!(
                    "Keine Person mit der Nummer {id}.",
                    "No person with the number {id}."
                )
            })
    };
    let leer = json!({});
    let neu = a.get("neu").unwrap_or(&leer);
    Ok(match noetig(text_angabe(a, "art")?, "art")? {
        art @ ("zusammenfuehren" | "verschieden" | "verschieden_aufheben") => {
            let mut personen = Vec::new();
            for v in liste(a, "personen")? {
                let id = v.as_i64().ok_or(tr!(
                    "„personen“ sind Nummern von Personen.",
                    "“personen” are numbers of persons."
                ))?;
                personen.push(kennung(id)?);
            }
            match art {
                "verschieden" => VorschlagInhalt::Verschieden { personen },
                "verschieden_aufheben" => VorschlagInhalt::VerschiedenAufheben { personen },
                _ => VorschlagInhalt::Zusammenfuehren { personen },
            }
        }
        "vater_sohn" => VorschlagInhalt::VaterSohn {
            vater: kennung(nummer("vater")?)?,
            sohn: kennung(nummer("sohn")?)?,
        },
        art @ ("zuordnung_bestaetigen" | "zuordnung_ablehnen") => VorschlagInhalt::Zuordnung {
            zuordnung: nummer("zuordnung")?,
            bestaetigen: art == "zuordnung_bestaetigen",
        },
        "person_umbenennen" => {
            let id = nummer("person")?;
            nur_felder(neu, &["vorname", "nachname"])?;
            let person = kennung(id)?;
            let (vorname, nachname) = p.person_name(id).map_err(kern_fehler)?.ok_or_else(|| {
                trf!(
                    "Keine Person mit der Nummer {id}.",
                    "No person with the number {id}."
                )
            })?;
            let oder = |name: &str, bisher: String| match neu.get(name) {
                Some(_) => text(neu, name),
                None => Ok(bisher),
            };
            VorschlagInhalt::PersonUmbenennen {
                person,
                vorname: oder("vorname", vorname)?,
                nachname: oder("nachname", nachname)?,
            }
        }
        "familienname" => {
            nur_felder(neu, &["nachname"])?;
            VorschlagInhalt::Familienname {
                formen: liste(a, "formen")?
                    .iter()
                    .map(|f| f.as_str().map(str::to_owned))
                    .collect::<Option<_>>()
                    .ok_or(tr!(
                        "„formen“ sind Schreibungen des Familiennamens.",
                        "“formen” are spellings of the family name."
                    ))?,
                neu: noetig(text_angabe(neu, "nachname")?, "neu.nachname")?.to_owned(),
            }
        }
        "abschrift" => {
            nur_felder(neu, &["abschrift_von"])?;
            if neu.get("abschrift_von").is_none() {
                return Err(tr!(
                    "Die Angabe „neu.abschrift_von“ fehlt; null hebt es auf.",
                    "“neu.abschrift_von” is missing; null clears it."
                )
                .into());
            }
            VorschlagInhalt::Abschrift {
                quelle: nummer("quelle")?,
                original: zahl_angabe(neu, "abschrift_von")?,
            }
        }
        "quelle_zaehlung" => {
            nur_felder(neu, &["zaehlung"])?;
            VorschlagInhalt::QuelleZaehlung {
                quelle: nummer("quelle")?,
                zaehlung: noetig(zaehlung(p, neu)?, "neu.zaehlung")?,
            }
        }
        "fundstelle_loeschen" => VorschlagInhalt::FundstelleLoeschen {
            fundstelle: nummer("fundstelle")?,
        },
        "fundstelle_aendern" => {
            let id = nummer("fundstelle")?;
            let mut e = p.erfassung_von(id).map_err(kern_fehler)?.ok_or_else(|| {
                trf!(
                    "Keine Fundstelle mit der Nummer {id}.",
                    "No source entry with the number {id}."
                )
            })?;
            nur_felder(
                neu,
                &["angabe", "haus", "wortlaut", "bemerkung", "personen"],
            )?;
            let da = |name: &str| neu.get(name).is_some();
            if da("angabe") {
                e.angabe = text(neu, "angabe")?;
            }
            if da("haus") {
                e.haus = haus(neu)?;
            }
            if da("wortlaut") {
                e.originaltext = text(neu, "wortlaut")?;
            }
            if da("bemerkung") {
                e.bemerkung = text(neu, "bemerkung")?;
            }
            if da("personen") {
                e.nennungen = alle(liste(neu, "personen")?, nennung)?;
            }
            VorschlagInhalt::FundstelleAendern {
                fundstelle: id,
                neu: Box::new(e),
            }
        }
        "quelle_aendern" => {
            let id = nummer("quelle")?;
            let q = p
                .quellen_info()
                .map_err(kern_fehler)?
                .into_iter()
                .find(|q| q.id == id)
                .ok_or_else(|| {
                    trf!(
                        "Keine Quelle mit der Nummer {id}.",
                        "No source with the number {id}."
                    )
                })?;
            const NEU: &[&str] = &[
                "titel",
                "art_der_quelle",
                "signatur",
                "archiv",
                "von",
                "bis",
                "bearbeitung",
            ];
            nur_felder(neu, NEU)?;
            // was nicht genannt ist, bleibt
            let mut ganz = json!({
                "titel": q.titel, "art_der_quelle": q.typ, "signatur": q.signatur,
                "archiv": q.archiv, "von": q.von, "bis": q.bis, "bearbeitung": q.bearbeitung,
            });
            for f in NEU {
                if let Some(v) = neu.get(*f) {
                    ganz[*f] = v.clone();
                }
            }
            VorschlagInhalt::QuelleAendern {
                quelle: id,
                neu: angaben(&ganz)?,
            }
        }
        "karte_aendern" => {
            let id = nummer("zeichnung")?;
            let mut n = p
                .zeichnung(id)
                .map_err(kern_fehler)?
                .ok_or_else(|| {
                    trf!(
                        "Kein Grundstück und keine Straße mit der Nummer {id}.",
                        "No plot and no street with the number {id}."
                    )
                })?
                .angaben();
            nur_felder(neu, &["name", "haeuser", "von", "bis"])?;
            if neu.get("name").is_some() {
                n.name = Some(text(neu, "name")?);
            }
            if neu.get("haeuser").is_some() {
                n.haeuser = liste(neu, "haeuser")?
                    .iter()
                    .map(|h| match h {
                        Value::Number(n) => Ok(n.to_string()),
                        Value::String(s) => Ok(s.clone()),
                        _ => Err(tr!(
                            "„haeuser“ sind Hausnummern.",
                            "“haeuser” are house numbers."
                        )
                        .to_owned()),
                    })
                    .collect::<Result<_, _>>()?;
            }
            // `null` nimmt ein Jahr weg
            let jahr = |name: &str, bisher: Option<i32>| -> Result<Option<i32>, String> {
                match neu.get(name) {
                    None => Ok(bisher),
                    Some(Value::Null) => Ok(None),
                    Some(_) => zahl_angabe(neu, name)?
                        .map(|j| {
                            i32::try_from(j).map_err(|_| {
                                trf!("„{name}“ ist kein Jahr.", "“{name}” is not a year.")
                            })
                        })
                        .transpose(),
                }
            };
            (n.von, n.bis) = (jahr("von", n.von)?, jahr("bis", n.bis)?);
            VorschlagInhalt::ZeichnungAendern {
                zeichnung: id,
                neu: n,
            }
        }
        art => mcp_ordnung::inhalt(p, art, a, neu)?.ok_or_else(|| {
            trf!(
                "Die Art „{art}“ gibt es nicht.",
                "There is no kind “{art}”."
            )
        })?,
    })
}

pub(crate) fn begruendung(a: &Value) -> Result<&str, String> {
    noetig(text_angabe(a, "begruendung")?, "begruendung")
}

/// Alle Werkzeuge hier, die etwas eintragen oder ändern.
pub(crate) const SCHREIBEND: [&str; 9] = [
    "durchgang_beginnen",
    "quelle_eintragen",
    "fundstellen_eintragen",
    "eintrag_berichtigen",
    "aendern",
    "aenderung_zuruecknehmen",
    "durchgang_zuruecknehmen",
    "lesepult_einlesen",
    "vorschlagen",
];

const ENTSCHEIDET: sprache::Wort = sprache::Wort::neu(
    "der Nutzer in Hausgeschichte: Prüfen › Von KI",
    "the user in Hausgeschichte: Review › From AI",
);

pub(crate) fn aendern(p: &mut Projekt, a: &Value) -> Antwort {
    let (d, grund, inhalt) = (durchgang(a)?, begruendung(a)?, inhalt(p, a)?);
    Ok(
        match p.ki_aendern(d, &inhalt, grund).map_err(kern_fehler)? {
            KiErgebnis::Geaendert(id) => json!({"geaendert": true, "aenderung": id}),
            KiErgebnis::Vorgeschlagen(id) => json!({
                "geaendert": false, "vorschlag": id, "entscheidet": ENTSCHEIDET.t(),
                "warum": tr!("Das hat schon ein Mensch entschieden. Deshalb ist es nur ein Vorschlag.", "A human has already decided this. So it is only a suggestion."),
            }),
        },
    )
}

pub(crate) fn aenderung_zuruecknehmen(p: &mut Projekt, a: &Value) -> Antwort {
    let id = noetig(zahl_angabe(a, "aenderung")?, "aenderung")?;
    p.ki_aenderung_verwerfen(durchgang(a)?, id)
        .map_err(kern_fehler)?;
    Ok(json!({"zurueckgenommen": id}))
}

/// Nur der eigene: Was ein anderes Programm getan hat, nimmt der Nutzer zurück.
pub(crate) fn durchgang_zuruecknehmen(p: &mut Projekt, q: &Quellen, a: &Value) -> Antwort {
    let id = durchgang(a)?;
    let d = p
        .durchgang(id)
        .map_err(kern_fehler)?
        .ok_or_else(|| trf!("Durchgang {id} gibt es nicht.", "There is no pass {id}."))?;
    if d.programm != *q.programm.borrow() {
        return Err(trf!(
            "Durchgang {id} ist von {}. Den kann nur der Nutzer zurücknehmen.",
            "Pass {id} is by {}. Only the user can undo it.",
            d.programm
        ));
    }
    let z = p.durchgang_verwerfen(id).map_err(kern_fehler)?;
    Ok(json!({
        "fundstellen_entfernt": z.entfernt,
        "aenderungen_zurueckgenommen": z.aenderungen,
        "geblieben_weil_geprueft_oder_weiterbearbeitet": z.geblieben + z.aenderungen_geblieben,
    }))
}

pub(crate) fn vorschlagen(p: &mut Projekt, a: &Value) -> Antwort {
    let (d, grund, inhalt) = (durchgang(a)?, begruendung(a)?, inhalt(p, a)?);
    let id = p.vorschlagen(d, &inhalt, grund).map_err(kern_fehler)?;
    Ok(json!({"vorschlag": id, "entscheidet": ENTSCHEIDET.t()}))
}

/// Beschreibung eines Objekts mit Feldern.
pub(crate) fn obj(felder: Value, noetig: Value) -> Value {
    json!({
        "type": "object", "properties": felder, "required": noetig,
        "additionalProperties": false,
    })
}

/// Nimmt die Felder von `mehr` auf.
fn dazu(m: &mut Value, mehr: Value) {
    if let (Some(m), Value::Object(mehr)) = (m.as_object_mut(), mehr) {
        m.extend(mehr);
    }
}

/// Beschreibung der schreibenden Werkzeuge: Name, Titel, Text, Felder, nötige Felder.
pub(crate) fn werkzeuge(
    zaehlung: &Value,
    quelle: &Value,
) -> Vec<(
    &'static str,
    &'static str,
    &'static str,
    Value,
    &'static [&'static str],
)> {
    let t = |text: &str| json!({"type": "string", "description": text});
    let z = |text: &str| json!({"type": "integer", "description": text});
    let durchgang = z("Nummer aus durchgang_beginnen");
    let person = json!({
        "rolle": t("Besitzer, Eintritt, Austritt oder wie die Quelle sie nennt, z. B. Pate; sonst „Genannt“"),
        "vorname": t("Wie in der Quelle geschrieben"),
        "nachname": t("Wie in der Quelle geschrieben"),
        "beruf": t("Nur wenn er dasteht"),
        "zusatz": t("z. B. „jung“, „Witwe“"),
        "jahr": z("Nur wenn es bei dieser Person dasteht"),
        "folge": {
            "type": "string", "enum": ["gemeinsam", "nachfolger"],
            "description": "gemeinsam: mit der vorigen Person zugleich („und“); nachfolger: löst sie ab („nun“)",
        },
    });
    let mut felder = json!({
        "angabe": t("Stelle in der Quelle, z. B. „S. 34“ oder „Nr. 102“"),
        "haus": t("Hausnummer; weglassen, wenn keine dasteht"),
        "wortlaut": t("Der genaue Text der Stelle, Zeile für Zeile. Pflicht: Daran prüft der Mensch"),
        "bemerkung": t("Eigene Anmerkung, nicht der Wortlaut"),
        "personen": {"type": "array", "items": obj(person.clone(), json!(["nachname"]))},
        "gebaeude": {"type": "array", "items": obj(json!({
            "art": t("z. B. Wohnhaus, Scheuer"),
            "wert": t("Wie er dasteht, z. B. „100 fl.“"),
            "wert_neu": t("Neuschätzung"),
            "datum": t("Datum oder Jahr der Schätzung"),
            "bemerkung": t("z. B. Nebennummer"),
        }), json!(["art"]))},
        "unsicher": {
            "type": "array", "items": {"type": "string"},
            "description": "Was unsicher gelesen oder gedeutet ist, je ein kurzer Satz. Die Stelle zählt dann erst, wenn der Nutzer sie geprüft hat",
        },
    });
    let fundstelle = obj(felder.clone(), json!(["angabe", "wortlaut"]));
    // Beim Ändern und Vorschlagen: nur was sich ändert, Personen mit der Nummer ihrer Nennung
    let mut person_neu = person;
    person_neu["nennung"] =
        z("Nummer der bestehenden Nennung aus fundstelle_lesen; ohne sie entsteht eine neue");
    felder["personen"] = json!({
        "type": "array", "items": obj(person_neu, json!(["nachname"])),
        "description": "Die ganze Liste, wie sie danach sein soll",
    });
    for (name, text) in [
        ("titel", "Titel der Quelle"),
        ("art_der_quelle", "z. B. Brandkataster, Bürgerbuch"),
        ("signatur", "Signatur im Archiv"),
        ("archiv", "Name des Archivs"),
        ("bearbeitung", "Wer abgeschrieben hat"),
    ] {
        felder[name] = t(text);
    }
    felder["von"] = z("Erstes Jahr");
    felder["bis"] = z("Letztes Jahr");
    felder["name"] = t("Straßenname, beim Grundstück Name oder Flurnummer; Name der neuen Zählung");
    felder["haeuser"] = json!({
        "type": "array", "items": {"type": "string"},
        "description": "Alle Hausnummern, zu denen das Grundstück gehört",
    });
    felder["vorname"] = t("Neuer Vorname der Person");
    felder["nachname"] = t("Neuer Nachname");
    felder["abschrift_von"] = json!({
        "type": ["integer", "null"],
        "description": "Nummer der Quelle, die abgeschrieben wurde; null, wenn es keine Abschrift ist",
    });
    felder["zaehlung"] = zaehlung.clone();
    dazu(&mut felder, mcp_ordnung::felder_neu());
    for weg in ["gebaeude", "unsicher"] {
        felder.as_object_mut().map(|m| m.remove(weg));
    }
    let mut quelle_neu = json!({"durchgang": durchgang, "zaehlung": zaehlung});
    for f in [
        "titel",
        "art_der_quelle",
        "signatur",
        "archiv",
        "von",
        "bis",
        "bearbeitung",
    ] {
        quelle_neu[f] = felder[f].clone();
    }
    const ARTEN: &str = "zusammenfuehren: personen (die erste bleibt). verschieden: personen gleichen Namens, die nicht dieselbe sind. vater_sohn: vater und sohn. Vor diesen dreien personen_vergleichen. verschieden_aufheben: personen, die doch dieselbe sein können. person_umbenennen: person und neu mit vorname, nachname, auch zum Tauschen. familienname: formen (Schreibungen aus schreibweisen) und neu mit nachname; gilt in allen Häusern, der Wortlaut der Quelle bleibt. zuordnung_bestaetigen und zuordnung_ablehnen: zuordnung. fundstelle_aendern: fundstelle und neu, nur mit dem, was sich ändert. fundstelle_loeschen: fundstelle. quelle_aendern: quelle und neu. abschrift: quelle und neu mit abschrift_von; gleiche Namen im selben Haus werden dabei zusammengeführt. quelle_zaehlung: quelle und neu mit zaehlung, wenn ihre Hausnummern zu einer anderen Zählung gehören. karte_aendern: zeichnung und neu mit name, haeuser, von (gibt es seit) und bis (bis vor dieses Jahr), null nimmt ein Jahr weg; immer nur ein Vorschlag, Lage und Form zeichnet der Nutzer.";
    let mut arten = vec![
        "zusammenfuehren",
        "verschieden",
        "verschieden_aufheben",
        "vater_sohn",
        "person_umbenennen",
        "familienname",
        "zuordnung_bestaetigen",
        "zuordnung_ablehnen",
        "fundstelle_aendern",
        "fundstelle_loeschen",
        "quelle_aendern",
        "abschrift",
        "quelle_zaehlung",
        "karte_aendern",
    ];
    arten.extend(mcp_ordnung::ARTEN);
    let arten_text = format!("{ARTEN}{}", mcp_ordnung::ARTEN_TEXT);
    let mut was_neu = json!({
        "durchgang": durchgang,
        "art": {
            "type": "string", "description": arten_text, "enum": arten,
        },
        "begruendung": t("Woran es zu erkennen ist, mit Fundstellen"),
        "personen": {"type": "array", "items": {"type": "integer"}, "description": "Nummern der Personen"},
        "person": z("Nummer der Person"),
        "formen": {"type": "array", "items": {"type": "string"}, "description": "Bisherige Schreibungen des Familiennamens"},
        "vater": z("Nummer der Person, die der Vater ist"),
        "sohn": z("Nummer der Person, die der Sohn ist"),
        "zuordnung": z("Nummer der Zuordnung aus haus_lesen"),
        "fundstelle": z("Nummer der Fundstelle"),
        "zeichnung": z("Nummer eines Grundstücks oder einer Straße aus karte_lesen"),
        "quelle": quelle,
        "neu": obj(felder, json!([])),
    });
    dazu(&mut was_neu, mcp_ordnung::felder());
    vec![
        (
            "durchgang_beginnen",
            tr!("Durchgang beginnen", "Begin a pass"),
            tr!(
                "Vor dem Eintragen, Ändern oder Vorschlagen: ein Durchgang je Auftrag. Der Nutzer kann ihn in Hausgeschichte als Ganzes zurücknehmen.",
                "Before entering, changing or suggesting: one pass per task. The user can undo it as a whole in Hausgeschichte."
            ),
            json!({"beschreibung": t("Was eingetragen wird, z. B. „Bürgerbuch 1820 bis 1830, S. 12 bis 19“")}),
            &["beschreibung"],
        ),
        (
            "quelle_eintragen",
            tr!("Quelle eintragen", "Enter source"),
            tr!(
                "Legt eine neue Quelle an. Vorher in projekt_uebersicht nachsehen, ob es sie schon gibt.",
                "Creates a new source. Check in projekt_uebersicht first whether it already exists."
            ),
            quelle_neu,
            &["durchgang", "titel"],
        ),
        (
            "fundstellen_eintragen",
            tr!("Fundstellen eintragen", "Enter source entries"),
            tr!(
                "Trägt bis zu 100 Stellen einer Quelle ein, alle oder keine. Möglichst viele auf einmal: Jeder Aufruf unterbricht den Nutzer in der App. Sie gelten sofort und stehen beim Nutzer unter „Prüfen“; mit „unsicher“ zählen sie erst nach seinem Prüfen.",
                "Enters up to 100 entries of a source, all or none. As many as possible at once: every call interrupts the user in the app. They count at once and appear under “Review”; with “unsicher” they count only after the user has reviewed them."
            ),
            json!({
                "durchgang": durchgang, "quelle": quelle,
                "fundstellen": {"type": "array", "minItems": 1, "maxItems": 100, "items": fundstelle},
            }),
            &["durchgang", "quelle", "fundstellen"],
        ),
        (
            "eintrag_berichtigen",
            tr!("Eigenen Eintrag berichtigen", "Correct own entry"),
            tr!(
                "Ersetzt eine Fundstelle aus demselben Durchgang ganz, solange kein Mensch sie geprüft oder geändert hat. Alles andere: aendern oder vorschlagen.",
                "Replaces a source entry from the same pass entirely, as long as no human has reviewed or changed it. Everything else: aendern or vorschlagen."
            ),
            json!({
                "durchgang": durchgang, "fundstelle": z("Nummer der Fundstelle"), "neu": fundstelle,
            }),
            &["durchgang", "fundstelle", "neu"],
        ),
        (
            "durchgang_lesen",
            tr!("Durchgang lesen", "Read pass"),
            tr!(
                "Ohne Nummer: alle Durchgänge. Mit Nummer: was davon noch kein Mensch geprüft hat, mit den Nummern der Änderungen, etwa um später weiterzumachen.",
                "Without a number: all passes. With a number: what no human has reviewed yet, with the numbers of the changes, e.g. to continue later."
            ),
            json!({"durchgang": durchgang}),
            &[],
        ),
        (
            "aendern",
            tr!("Vorhandenes ändern", "Change existing data"),
            tr!(
                "Ändert Vorhandenes sofort. Nur wenn die Belege es sicher machen, sonst vorschlagen. Der Nutzer sieht jede Änderung unter „Prüfen“ und kann sie einzeln zurücknehmen. Was schon ein Mensch entschieden hat, wird nur vorgeschlagen; die Antwort sagt es. Die Angaben sind dieselben wie bei vorschlagen.",
                "Changes existing data at once. Only if the evidence makes it certain, otherwise vorschlagen. The user sees every change under “Review” and can undo it individually. What a human has already decided is only suggested; the answer says so. The arguments are the same as for vorschlagen."
            ),
            was_neu.clone(),
            &["durchgang", "art", "begruendung"],
        ),
        (
            "aenderung_zuruecknehmen",
            tr!("Eigene Änderung zurücknehmen", "Undo own change"),
            tr!(
                "Nimmt eine Änderung aus demselben Durchgang zurück, solange kein Mensch sie geprüft hat.",
                "Undoes a change from the same pass, as long as no human has reviewed it."
            ),
            json!({
                "durchgang": durchgang,
                "aenderung": z("Nummer aus aendern oder durchgang_lesen"),
            }),
            &["durchgang", "aenderung"],
        ),
        (
            "durchgang_zuruecknehmen",
            tr!("Eigenen Durchgang zurücknehmen", "Undo own pass"),
            tr!(
                "Nimmt einen eigenen Durchgang als Ganzes zurück. Was ein Mensch schon geprüft oder weiterbearbeitet hat, bleibt.",
                "Undoes one of your own passes as a whole. What a human has already reviewed or worked on stays."
            ),
            json!({"durchgang": durchgang}),
            &["durchgang"],
        ),
        (
            "lesepult_einlesen",
            tr!("Aus dem Lesepult einlesen", "Read in from Lesepult"),
            tr!(
                "Liest eine Übergabe ein, die lesepult_lesen nennt. Beim ersten Mal wird jeder Band eine neue Quelle und eine Zählung gleichen Namens verwendet, wenn nichts anderes angegeben ist. Danach lesepult_lesen: Vielleicht gibt es Fragen.",
                "Reads in a handover named by lesepult_lesen. The first time, each volume becomes a new source and a numbering of the same name is used unless stated otherwise. Then call lesepult_lesen: there may be questions."
            ),
            json!({
                "durchgang": durchgang,
                "datei": t("Name der Übergabe aus lesepult_lesen"),
                "begruendung": t("Warum, z. B. „vom Nutzer gewünscht“"),
                "zaehlungen": {
                    "type": "array", "description": "Nur beim ersten Mal: welche Zählung hier gemeint ist",
                    "items": obj(json!({
                        "name": t("Name in der Übergabe"),
                        "ist": t("Name der Zählung hier; weglassen, wenn sie neu ist"),
                    }), json!(["name"])),
                },
                "baende": {
                    "type": "array", "description": "Nur beim ersten Mal: welcher Band eine vorhandene Quelle ist",
                    "items": obj(json!({"band": t("Band in der Übergabe"), "quelle": quelle}), json!(["band"])),
                },
            }),
            &["durchgang", "datei", "begruendung"],
        ),
        (
            "vorschlagen",
            tr!("Änderung vorschlagen", "Suggest a change"),
            tr!(
                "Schlägt vor, Vorhandenes zu ändern, wenn es nicht sicher ist; der Nutzer entscheidet, bis dahin gilt es nicht.",
                "Suggests changing existing data when it is not certain; the user decides, and until then it does not count."
            ),
            was_neu,
            &["durchgang", "art", "begruendung"],
        ),
    ]
}
