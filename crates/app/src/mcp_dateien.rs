//! Werkzeuge der KI-Anbindung für Dateien im Ordner „Austausch“ und für neue Projekte.

use std::path::{Path, PathBuf};

use import_tabelle::{Beginn, Spalte, Tabelle, Zuordnung, buchstabe};
use kern::{Projekt, VorschlagInhalt};
use serde_json::{Map, Value, json};

use crate::mcp::{
    Antwort, Quellen, TEIL, kern_fehler, noetig, pfad_von, text_angabe, zaehlung, zahl_angabe,
};
use crate::mcp_eintragen::{angaben, begruendung, durchgang, jahr, liste, obj};
use crate::{austausch, freigabe, zuletzt};

/// So viele Zeilen und Einträge nennt tabelle_ansehen, wenn nichts anderes verlangt ist.
const ZEILEN: usize = 25;
const EINTRAEGE: usize = 15;
const PROJEKT: &str = "hausgeschichte";

const SPALTEN: [(&str, Spalte); 16] = [
    ("nicht_uebernehmen", Spalte::Ohne),
    ("hausnummer", Spalte::Hausnummer),
    ("stelle", Spalte::Stelle),
    ("vorname_nachname", Spalte::Name),
    ("nachname_vorname", Spalte::NachnameVorname),
    ("vorname", Spalte::Vorname),
    ("nachname", Spalte::Nachname),
    ("beruf", Spalte::Beruf),
    ("zusatz", Spalte::Zusatz),
    ("rolle", Spalte::Rolle),
    ("jahr", Spalte::Jahr),
    ("datum", Spalte::Datum),
    ("bemerkung", Spalte::Bemerkung),
    ("gebaeude", Spalte::Gebaeude),
    ("wert", Spalte::Wert),
    ("wert_neu", Spalte::WertNeu),
];

fn endung(p: &Path) -> String {
    p.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn ist_tabelle(p: &Path) -> bool {
    ["ods", "xlsx", "xls", "csv", "tsv", "txt"].contains(&endung(p).as_str())
}

/// Projektdateien im Austauschordner; sie sind ohne Umweg über die App zu lesen.
pub(crate) fn projekte(q: &Quellen) -> Vec<PathBuf> {
    // hier nur nachsehen, nichts anlegen
    q.beispiel
        .iter()
        .map(|b| b.join("Austausch"))
        .find(|o| o.is_dir())
        .map(|o| austausch::dateien(&o))
        .unwrap_or_default()
        .into_iter()
        .map(|(_, p)| p)
        .filter(|p| endung(p) == PROJEKT)
        .collect()
}

pub(crate) fn auflisten(q: &Quellen) -> Antwort {
    let o = austausch::ordner(&q.beispiel)?;
    let l: Vec<Value> = austausch::dateien(&o)
        .iter()
        .map(|(n, p)| {
            let art = match endung(p).as_str() {
                PROJEKT => "projekt",
                "svg" | "png" | "jpg" | "jpeg" => "karte",
                _ if ist_tabelle(p) => "tabelle",
                _ => "sonstiges",
            };
            json!({"datei": n, "art": art, "bytes": p.metadata().map(|m| m.len()).ok()})
        })
        .collect();
    Ok(json!({"ordner": o.display().to_string(), "dateien": l}))
}

pub(crate) fn projekt_anlegen(q: &Quellen, a: &Value) -> Antwort {
    let zuletzt_datei = q.zuletzt.as_deref().ok_or(tr!(
        "Die Liste der Projekte ist hier nicht erreichbar.",
        "The list of projects cannot be reached here."
    ))?;
    if !freigabe::neue_projekte(Some(zuletzt_datei)) {
        return Err(tr!(
            "Eine KI darf hier keine Projekte anlegen. Der Nutzer kann es in Hausgeschichte \
             einschalten: Einstellungen › KI.",
            "An AI may not create projects here. The user can allow it in Hausgeschichte: \
             Settings › AI."
        )
        .into());
    }
    let wunsch = noetig(text_angabe(a, "name")?, "name")?;
    let name = austausch::dateiname(wunsch).ok_or_else(|| {
        trf!(
            "„{wunsch}“ geht nicht als Name einer Datei.",
            "“{wunsch}” does not work as a file name."
        )
    })?;
    let ordner = austausch::ordner(&q.beispiel)?;
    let ordner = ordner.parent().unwrap_or(&ordner);
    let pfad = ordner.join(format!("{name}.{PROJEKT}"));
    drop(Projekt::neu(&pfad).map_err(kern_fehler)?);
    zuletzt::merken(zuletzt_datei, &pfad);
    freigabe::setzen(Some(zuletzt_datei), &pfad, true)?;
    let name = crate::mcp::bekannte(q)
        .into_iter()
        .find(|(_, p)| *p == pfad)
        .map(|(n, _)| n)
        .ok_or(tr!(
            "Das Projekt ließ sich nicht in die Liste der Projekte aufnehmen.",
            "The project could not be added to the list of projects."
        ))?;
    Ok(json!({"projekt": name, "ki_darf_eintragen": true}))
}

/// Die genannten Tabellen: eine, oder alle Brandkataster-Abschriften zusammen.
fn tabellen(q: &Quellen, a: &Value) -> Result<(Vec<PathBuf>, bool), String> {
    let o = austausch::ordner(&q.beispiel)?;
    let mut pfade = Vec::new();
    for v in liste(a, "dateien")? {
        let n = v.as_str().ok_or(tr!(
            "„dateien“ sind Namen von Dateien.",
            "“dateien” are names of files."
        ))?;
        let p = austausch::datei(&o, n)?;
        if !ist_tabelle(&p) {
            return Err(trf!(
                "„{n}“ ist keine Tabelle (.ods, .xlsx, .xls oder .csv).",
                "“{n}” is not a table (.ods, .xlsx, .xls or .csv)."
            ));
        }
        pfade.push(p);
    }
    let brandkataster = import_tabelle::brandkataster(&pfade);
    match pfade.len() {
        0 => Err(tr!("Die Angabe „dateien“ fehlt.", "“dateien” is missing.").into()),
        1 => Ok((pfade, brandkataster)),
        _ if brandkataster => Ok((pfade, true)),
        _ => Err(tr!(
            "Eine Tabelle je Aufruf. Mehrere zugleich gehen nur bei den Brandkataster-Abschriften.",
            "One table per call. Several at once work only for the fire register transcripts."
        )
        .into()),
    }
}

/// Der Vorschlag der App, geändert nach den Angaben.
fn zuordnung(t: &Tabelle, a: &Value) -> Result<Zuordnung, String> {
    let mut z = import_tabelle::vorschlag(t);
    match a.get("spalten") {
        None | Some(Value::Null) => {}
        Some(Value::Object(m)) => {
            for (b, was) in m {
                let i = (0..z.spalten.len())
                    .find(|i| buchstabe(*i) == b.to_uppercase())
                    .ok_or_else(|| {
                        trf!(
                            "Eine Spalte „{b}“ hat die Tabelle nicht.",
                            "The table has no column “{b}”."
                        )
                    })?;
                let was = was.as_str().unwrap_or_default();
                z.spalten[i] = SPALTEN
                    .iter()
                    .find(|(n, _)| *n == was)
                    .map(|(_, s)| *s)
                    .ok_or_else(|| {
                        let l: Vec<&str> = SPALTEN.iter().map(|s| s.0).collect();
                        trf!(
                            "Spalte {b}: „{was}“ gibt es nicht. Möglich: {}.",
                            "Column {b}: there is no “{was}”. Possible: {}.",
                            l.join(", ")
                        )
                    })?;
            }
        }
        Some(_) => {
            return Err(tr!(
                "„spalten“ ist ein Objekt wie {\"A\": \"hausnummer\"}.",
                "“spalten” is an object like {\"A\": \"hausnummer\"}."
            )
            .into());
        }
    }
    if let Some(nr) = zahl_angabe(a, "daten_ab_zeile")? {
        z.kopf = t
            .zeilen
            .iter()
            .position(|x| i64::from(x.nr) >= nr)
            .unwrap_or(t.zeilen.len());
    }
    match text_angabe(a, "neuer_eintrag")? {
        None => {}
        Some("jede_zeile") => z.beginn = Beginn::JedeZeile,
        Some("hausnummer") => z.beginn = Beginn::Hausnummer,
        Some(x) => {
            return Err(trf!(
                "„{x}“ gibt es nicht: jede_zeile oder hausnummer.",
                "There is no “{x}”: jede_zeile or hausnummer."
            ));
        }
    }
    if let Some(r) = text_angabe(a, "rolle")? {
        z.standard_rolle = r.into();
    }
    Ok(z)
}

fn eintrag(e: &import_tabelle::Eintrag) -> Value {
    let personen: Vec<Value> = e
        .nennungen
        .iter()
        .map(|n| {
            json!({
                "vorname": n.vorname, "nachname": n.nachname, "rolle": n.rolle, "beruf": n.beruf,
                "zusatz": n.zusatz, "jahr": n.jahr,
            })
        })
        .collect();
    let gebaeude: Vec<Value> = e
        .gebaeude
        .iter()
        .map(|g| {
            let da = |t: &String| Some(t.clone()).filter(|t| !t.is_empty());
            json!({"art": g.art, "wert": da(&g.wert), "wert_neu": da(&g.wert_neu)})
        })
        .collect();
    json!({
        "zeilen": [e.zeilen.0, e.zeilen.1], "stelle": e.stelle, "haus": e.haus,
        "personen": personen, "gebaeude": Some(gebaeude).filter(|g| !g.is_empty()),
        "bemerkung": e.bemerkung,
        "pruefgruende": Some(&e.pruefgruende).filter(|g| !g.is_empty()),
    })
}

pub(crate) fn tabelle_ansehen(p: &Projekt, q: &Quellen, a: &Value) -> Antwort {
    let (pfade, brandkataster) = tabellen(q, a)?;
    if brandkataster {
        return Ok(json!({
            "brandkataster": true,
            "geht_nicht": (!p.ist_leer().map_err(kern_fehler)?).then_some(
                tr!("Brandkataster-Abschriften gehen nur in ein neues, leeres Projekt.", "Fire register transcripts only go into a new, empty project.")),
        }));
    }
    let t = import_tabelle::lesen(&pfade[0])?;
    let z = zuordnung(&t, a)?;
    let spalten: Map<String, Value> = z
        .spalten
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let n = SPALTEN.iter().find(|x| x.1 == *s).map(|x| x.0);
            (buchstabe(i), json!(n))
        })
        .collect();
    let ab = usize::try_from(zahl_angabe(a, "ab")?.unwrap_or(0)).unwrap_or(0);
    let hoechstens = zahl_angabe(a, "hoechstens")?
        .map_or(ZEILEN, |n| usize::try_from(n).unwrap_or(1).clamp(1, TEIL));
    let zeilen: Vec<Value> = t
        .zeilen
        .iter()
        .skip(ab)
        .take(hoechstens)
        .map(|x| json!({"zeile": x.nr, "zellen": x.zellen}))
        .collect();
    let ende = ab + zeilen.len();
    let regeln = p.zuordnungsregeln().map_err(kern_fehler)?;
    let vorschau = match import_tabelle::eintraege_mit(&t, &z, &regeln) {
        Ok(l) => json!({
            "eintraege": l.len(),
            "davon_zu_pruefen": l.iter().filter(|e| !e.pruefgruende.is_empty()).count(),
            "die_ersten": l.iter().take(EINTRAEGE).map(eintrag).collect::<Vec<_>>(),
        }),
        Err(e) => json!({"geht_nicht": e}),
    };
    Ok(json!({
        "zeilen_insgesamt": t.zeilen.len(),
        "weiter_mit_ab": (ende < t.zeilen.len()).then_some(ende),
        "zeilen": zeilen,
        "gelesen_als": {
            "spalten": spalten,
            "daten_ab_zeile": t.zeilen.get(z.kopf).map(|x| x.nr),
            "neuer_eintrag": match z.beginn {
                Beginn::JedeZeile => "jede_zeile",
                Beginn::Hausnummer => "hausnummer",
            },
            "rolle": z.standard_rolle,
        },
        "vorschau": vorschau,
    }))
}

pub(crate) fn tabelle_importieren(p: &mut Projekt, q: &Quellen, a: &Value) -> Antwort {
    let (d, grund) = (durchgang(a)?, begruendung(a)?);
    let (pfade, brandkataster) = tabellen(q, a)?;
    let datei = pfade
        .iter()
        .filter_map(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(", ");
    let zahl = |s: &kern::Schreiber, quellen: &[i64]| -> kern::Result<usize> {
        quellen.iter().map(|q| s.fundstellen_zahl(*q)).sum()
    };
    let inhalt = |quellen: Vec<i64>, fundstellen| VorschlagInhalt::TabelleImportieren {
        datei: datei.clone(),
        quellen,
        fundstellen,
    };
    let (aenderung, (quellen, fundstellen)) = if brandkataster {
        let g = import_tabelle::vorbereiten(p, &pfade).map_err(|e| e.to_string())?;
        p.ki_importieren(d, grund, |s| {
            let quellen = g.schreiben(s)?;
            let n = zahl(s, &quellen)?;
            Ok(((quellen.clone(), n), inhalt(quellen, n)))
        })
    } else {
        noetig(text_angabe(a, "titel")?, "titel")?;
        let quelle = angaben(a)?;
        let z = zaehlung(p, a)?;
        let t = import_tabelle::lesen(&pfade[0])?;
        let regeln = p.zuordnungsregeln().map_err(kern_fehler)?;
        let l = import_tabelle::eintraege_mit(&t, &zuordnung(&t, a)?, &regeln)?;
        p.ki_importieren(d, grund, |s| {
            let x = import_tabelle::speichern_in(s, &quelle, z, &l)?;
            let (quellen, n) = (vec![x.quelle], l.len());
            Ok(((quellen.clone(), n), inhalt(quellen, n)))
        })
    }
    .map_err(kern_fehler)?;
    Ok(json!({"aenderung": aenderung, "quellen": quellen, "eingetragen": fundstellen}))
}

pub(crate) fn karte_importieren(p: &mut Projekt, q: &Quellen, a: &Value) -> Antwort {
    let (d, grund) = (durchgang(a)?, begruendung(a)?);
    let datei = noetig(text_angabe(a, "datei")?, "datei")?;
    let pfad = austausch::datei(&austausch::ordner(&q.beispiel)?, datei)?;
    let zaehlung_id = match zaehlung(p, a)? {
        Some(z) => z,
        None => match p.zaehlungen().map_err(kern_fehler)?.as_slice() {
            [z] => z.id,
            _ => {
                return Err(tr!(
                    "In welcher Zählung gelten die Hausnummern? „zaehlung“ fehlt.",
                    "Which numbering do the house numbers belong to? “zaehlung” is missing."
                )
                .into());
            }
        },
    };
    let plan = kern::NeuerPlan {
        name: noetig(text_angabe(a, "name")?, "name")?.into(),
        zaehlung_id,
        jahr: jahr(a, "jahr")?,
        herkunft: text_angabe(a, "herkunft")?.map(str::to_owned),
        ..Default::default()
    };
    let unlesbar = |e: std::io::Error| {
        trf!(
            "„{datei}“ lässt sich nicht lesen: {e}",
            "“{datei}” cannot be read: {e}"
        )
    };
    let fertig = |karte: i64| VorschlagInhalt::KarteImportieren {
        karte,
        name: plan.name.clone(),
    };
    let (aenderung, (karte, unklar)) = match endung(&pfad).as_str() {
        "svg" => {
            let svg = std::fs::read_to_string(&pfad).map_err(unlesbar)?;
            p.ki_importieren(d, grund, |s| {
                let (id, unklar) = kern::karte::plan_svg_in(s, &plan, &svg)?;
                Ok(((id, unklar), fertig(id)))
            })
        }
        "png" | "jpg" | "jpeg" => {
            let bild = std::fs::read(&pfad).map_err(unlesbar)?;
            p.ki_importieren(d, grund, |s| {
                let id = kern::karte::plan_bild_in(s, &plan, &bild)?;
                Ok(((id, Vec::new()), fertig(id)))
            })
        }
        _ => {
            return Err(trf!(
                "„{datei}“ ist keine Karte (.svg, .png oder .jpg).",
                "“{datei}” is not a map (.svg, .png or .jpg)."
            ));
        }
    }
    .map_err(kern_fehler)?;
    let x = p.plan_abgleich(karte).map_err(kern_fehler)?;
    Ok(json!({
        "aenderung": aenderung, "karte": karte, "haeuser_auf_der_karte": x.zugeordnet,
        "nummern_ohne_haus_im_projekt": x.nur_im_plan,
        "haeuser_ohne_platz_auf_der_karte": x.nur_im_projekt.len(),
        "nicht_gedeutet": Some(unklar).filter(|u| !u.is_empty()),
    }))
}

pub(crate) fn exportieren(p: &Projekt, q: &Quellen, a: &Value) -> Antwort {
    let (name, _) = pfad_von(q, a)?;
    let o = austausch::ordner(&q.beispiel)?;
    let e = p.exportieren(&kern::export::jetzt()).map_err(kern_fehler)?;
    let stamm = austausch::dateiname(&name.to_lowercase()).unwrap_or_else(|| "haeuser".into());
    let datei = austausch::ablegen(&o, &stamm, "json", kern::als_json(&e).as_bytes())?;
    Ok(json!({"datei": datei, "ordner": o.display().to_string(), "haeuser": e.haeuser.len()}))
}

type Werkzeug = (
    &'static str,
    &'static str,
    &'static str,
    Value,
    &'static [&'static str],
);

/// Werkzeuge hier, die das Projekt ändern.
pub(crate) const SCHREIBEND: [&str; 2] = ["tabelle_importieren", "karte_importieren"];
/// Brauchen kein geöffnetes Projekt.
pub(crate) const OHNE_PROJEKT: [&str; 2] = ["austausch_auflisten", "projekt_anlegen"];

pub(crate) fn werkzeuge(zaehlung: &Value) -> Vec<Werkzeug> {
    let t = |text: &str| json!({"type": "string", "description": text});
    let z = |text: &str| json!({"type": "integer", "description": text});
    let durchgang = z("Nummer aus durchgang_beginnen");
    let grund = t("Warum, z. B. „vom Nutzer gewünscht“");
    let spalten: Map<String, Value> = (0..26)
        .map(|i| {
            let s = json!({"type": "string", "enum": SPALTEN.map(|s| s.0)});
            (buchstabe(i), s)
        })
        .collect();
    let mut lesart = json!({
        "dateien": {"type": "array", "minItems": 1, "items": {"type": "string"},
            "description": "Name einer Tabelle aus austausch_auflisten, oder alle Brandkataster-Abschriften (B VII 1 bis 5) zusammen"},
        "spalten": obj(json!(spalten), json!([])),
        "daten_ab_zeile": z("Erste Zeile nach den Überschriften"),
        "neuer_eintrag": {"type": "string", "enum": ["jede_zeile", "hausnummer"],
            "description": "Womit ein Eintrag beginnt; bei hausnummer gehören Zeilen ohne Nummer zum vorigen"},
        "rolle": t("Rolle der Personen, wenn keine Spalte sie nennt, z. B. Besitzer; sonst „Genannt“"),
    });
    lesart["spalten"]["description"] =
        json!("Nur was anders sein soll als erkannt, z. B. {\"B\": \"vorname_nachname\"}");
    lesart["spalten"]["additionalProperties"] = json!(true);
    let mut ansehen = lesart.clone();
    ansehen["ab"] = z("So viele Zeilen überspringen");
    ansehen["hoechstens"] = z("Höchstens so viele Zeilen, sonst 25");
    let mut einlesen = lesart;
    for (n, w) in [
        ("durchgang", durchgang.clone()),
        ("begruendung", grund.clone()),
        ("zaehlung", zaehlung.clone()),
        (
            "titel",
            t("Titel der neuen Quelle; bei Brandkataster-Abschriften unnötig"),
        ),
        ("signatur", t("Signatur im Archiv")),
        ("archiv", t("Name des Archivs")),
        ("art_der_quelle", t("z. B. Steuerliste")),
        ("von", z("Erstes Jahr")),
        ("bis", z("Letztes Jahr")),
        ("bearbeitung", t("Wer abgeschrieben hat")),
    ] {
        einlesen[n] = w;
    }
    vec![
        (
            "austausch_auflisten",
            tr!("Austauschordner", "Exchange folder"),
            tr!(
                "Nennt den Ordner „Austausch“ und was darin liegt. Nur dort liest und schreibt die Anbindung Dateien: Der Nutzer legt hinein, was eingelesen werden soll. Projekte darin stehen auch in projekte_auflisten.",
                "Names the “Austausch” folder and what is in it. Files are read and written only there: the user puts in what is to be imported. Projects in it also appear in projekte_auflisten."
            ),
            json!({}),
            &[],
        ),
        (
            "projekt_anlegen",
            tr!("Projekt anlegen", "Create project"),
            tr!(
                "Legt ein neues, leeres Projekt an, in das du eintragen darfst. Geht nur, wenn der Nutzer es in den Einstellungen erlaubt hat.",
                "Creates a new, empty project that you may enter data into. Works only if the user has allowed it in the settings."
            ),
            json!({"name": t("Name des Orts")}),
            &["name"],
        ),
        (
            "tabelle_ansehen",
            tr!("Tabelle ansehen", "View table"),
            tr!(
                "Zeigt eine Tabelle aus dem Austauschordner, wie ihre Spalten verstanden werden und welche Einträge daraus würden. Mit anderen Angaben so lange wiederholen, bis die Vorschau stimmt; dann tabelle_importieren mit denselben Angaben.",
                "Shows a table from the exchange folder, how its columns are understood and which entries would result. Repeat with other arguments until the preview is right; then tabelle_importieren with the same arguments."
            ),
            ansehen,
            &["dateien"],
        ),
        (
            "tabelle_importieren",
            tr!("Tabelle importieren", "Import table"),
            tr!(
                "Legt aus der Tabelle eine neue Quelle mit allen Einträgen an. Vorher tabelle_ansehen. Der Nutzer kann den Import unter „Prüfen“ gelten lassen oder zurücknehmen.",
                "Creates a new source with all entries from the table. Call tabelle_ansehen first. The user can accept or undo the import under “Review”."
            ),
            einlesen,
            &["durchgang", "dateien", "begruendung"],
        ),
        (
            "karte_importieren",
            tr!("Karte laden", "Load map"),
            tr!(
                "Lädt einen Plan aus dem Austauschordner: SVG mit Hausnummern wird zugeordnet, ein Scan (PNG, JPG) bleibt zunächst leer.",
                "Loads a map from the exchange folder: an SVG with house numbers is matched, a scan (PNG, JPG) stays empty at first."
            ),
            json!({
                "durchgang": durchgang, "begruendung": grund,
                "datei": t("Name aus austausch_auflisten"),
                "name": t("Name des Plans, z. B. „Uraufnahme“"),
                "jahr": z("Jahr des Plans"),
                "herkunft": t("Quelle oder Herkunft"),
                "zaehlung": zaehlung,
            }),
            &["durchgang", "datei", "name", "begruendung"],
        ),
        (
            "exportieren",
            tr!("Für die Website exportieren", "Export for the website"),
            tr!(
                "Schreibt das Projekt als JSON für die Website in den Austauschordner. Ändert nichts am Projekt und überschreibt keine Datei. Nur wenn der Nutzer es möchte.",
                "Writes the project as JSON for the website into the exchange folder. Changes nothing in the project and overwrites no file. Only if the user wants it."
            ),
            json!({}),
            &[],
        ),
    ]
}
