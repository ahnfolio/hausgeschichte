//! `hausgeschichte`: Kommandozeile zum Rust-Kern (Projektdatei, Import, Prüfliste, Export).

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use kern::Projekt;

#[derive(Parser)]
#[command(
    name = "hausgeschichte",
    version,
    about = "Haus- und Ortsforschung: Projektdatei, Import, Prüfliste, Export"
)]
struct Aufruf {
    #[command(subcommand)]
    befehl: Befehl,
}

/// Steht hinter Angaben, die unsicher sind oder die nur eine KI gelesen hat.
fn stand(p: kern::Pruefstand) -> String {
    match p.text() {
        "" => String::new(),
        t => format!(" ({t})"),
    }
}

#[derive(Subcommand)]
enum Befehl {
    /// Neue, leere Projektdatei anlegen
    Neu { datei: PathBuf },
    /// Daten in eine Projektdatei importieren
    Import {
        #[command(subcommand)]
        art: ImportArt,
    },
    /// Fundstellen mit unsicherer Deutung auflisten; mit --namen ähnlich geschriebene Personen,
    /// mit --arten die Prüfgründe nach Art gruppiert
    Pruefen {
        datei: PathBuf,
        #[arg(long)]
        namen: bool,
        #[arg(long, conflicts_with = "namen")]
        arten: bool,
    },
    /// Export für die Website schreiben (Format hausgeschichte/1)
    Export { datei: PathBuf, ziel: PathBuf },
    /// Zählungen auflisten; mit Name: Zählung anlegen und Quellen hineinlegen
    Zaehlung {
        datei: PathBuf,
        name: Option<String>,
        #[arg(long)]
        von: Option<i32>,
        #[arg(long)]
        bis: Option<i32>,
        /// Signatur oder Titel einer Quelle, die in diese Zählung gehört (mehrfach möglich)
        #[arg(long = "quelle")]
        quellen: Vec<String>,
    },
    /// Häuser zweier Zählungen einander zuordnen: Vorschläge berechnen und speichern
    Zuordnen {
        datei: PathBuf,
        alt: String,
        neu: String,
    },
    /// Fortlaufende Besitzerfolge eines Hauses mit allen Belegen
    Folge {
        datei: PathBuf,
        nr: String,
        /// Zählung der Hausnummer (sonst die erste, in der es die Nummer gibt)
        #[arg(long)]
        zaehlung: Option<String>,
    },
    /// Wertgeschichte eines Hauses: Versicherungswerte je Gebäude und Quelle
    Werte {
        datei: PathBuf,
        nr: String,
        /// Zählung der Hausnummer (sonst die erste, in der es die Nummer gibt)
        #[arg(long)]
        zaehlung: Option<String>,
    },
    /// Gleich oder ähnlich geschriebene Personen in verschiedenen Häusern, mit Einschätzung
    Personen {
        datei: PathBuf,
        /// Höchstens so viele Gruppen zeigen
        #[arg(long)]
        limit: Option<usize>,
    },
    /// Eine Person mit allen Nennungen, nach Haus
    Person { datei: PathBuf, id: i64 },
    /// Plan importieren: SVG (Hausnummern den Flächen zuordnen, Abgleich mit dem Projekt) oder Bild (PNG, JPG)
    Karte {
        datei: PathBuf,
        plan: PathBuf,
        /// Name des Plans
        #[arg(long)]
        name: String,
        /// Zählung, in der die Hausnummern des Plans gelten (Name)
        #[arg(long)]
        zaehlung: String,
        /// Stichjahr des Plans
        #[arg(long)]
        jahr: Option<i32>,
        /// Quelle oder Herkunft des Plans
        #[arg(long)]
        herkunft: Option<String>,
    },
    /// Pläne im Projekt auflisten
    Karten { datei: PathBuf },
    /// Angaben einer Quelle (Signatur oder Titel): mit --abschrift-von als Abschrift einer
    /// anderen markieren; Personen, die nur dadurch doppelt sind, werden zusammengeführt
    Quelle {
        datei: PathBuf,
        quelle: String,
        /// Signatur oder Titel der Vorlage, von der diese Quelle eine Abschrift ist
        #[arg(long, conflicts_with = "keine_abschrift")]
        abschrift_von: Option<String>,
        /// Markierung als Abschrift aufheben
        #[arg(long)]
        keine_abschrift: bool,
    },
    /// Zuordnungsregeln auflisten; mit --anwenden auf die ganze Projektdatei anwenden
    /// (Folge gemeinsam/Nachfolger, nicht zugeordnete Zeilen, „Genitiv-s?“)
    Regeln {
        datei: PathBuf,
        #[arg(long)]
        anwenden: bool,
    },
    /// Ältere Dateien reparieren: Personen aus dem Import, die Häuser gleicher Nummer in
    /// verschiedenen Zählungen verbinden, je Zählung trennen
    Reparieren { datei: PathBuf },
}

#[derive(Subcommand)]
enum ImportArt {
    /// Brandkataster-Abschriften B VII 1–5 (.ods)
    Brandkataster {
        datei: PathBuf,
        #[arg(required = true)]
        ods: Vec<PathBuf>,
    },
    /// Eine Tabelle (.ods, .xlsx, .csv) als neue Quelle; Spalten nach den Überschriften
    Tabelle {
        datei: PathBuf,
        tabelle: PathBuf,
        /// Titel der Quelle
        #[arg(long)]
        titel: String,
        #[arg(long)]
        signatur: Option<String>,
        #[arg(long)]
        archiv: Option<String>,
        #[arg(long)]
        von: Option<i32>,
        #[arg(long)]
        bis: Option<i32>,
        /// Wer abgeschrieben oder erfasst hat
        #[arg(long)]
        bearbeitung: Option<String>,
        /// Rolle der genannten Personen, wenn die Tabelle keine nennt
        #[arg(long)]
        rolle: Option<String>,
        /// Zählung der Hausnummern (wird angelegt, wenn es sie nicht gibt)
        #[arg(long)]
        zaehlung: Option<String>,
    },
}

fn main() -> ExitCode {
    match ausfuehren(Aufruf::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Fehler: {e:#}");
            ExitCode::from(1)
        }
    }
}

fn ausfuehren(aufruf: Aufruf) -> Result<()> {
    match aufruf.befehl {
        Befehl::Neu { datei } => {
            Projekt::neu(&datei)?;
            println!("Projekt angelegt: {}", datei.display());
        }
        Befehl::Import {
            art: ImportArt::Brandkataster { datei, ods },
        } => {
            let mut projekt = oeffnen(&datei, true)?;
            let z = import_brandkataster::import::importieren(&mut projekt, &ods)?;
            for (titel, gesamt, pruefen) in &z.fundstellen_je_quelle {
                println!("{titel}: {gesamt} Fundstellen, {pruefen} zu prüfen");
            }
            println!(
                "Häuser: {} · Personen: {} · Gebäude: {}",
                z.haeuser, z.personen, z.gebaeude
            );
        }
        Befehl::Import {
            art:
                ImportArt::Tabelle {
                    datei,
                    tabelle,
                    titel,
                    signatur,
                    archiv,
                    von,
                    bis,
                    bearbeitung,
                    rolle,
                    zaehlung,
                },
        } => {
            let mut projekt = oeffnen(&datei, true)?;
            let zaehlung = match zaehlung {
                Some(n) => Some(projekt.zaehlung_anlegen(&n, None, None)?),
                None => None,
            };
            let t = import_tabelle::lesen(&tabelle).map_err(anyhow::Error::msg)?;
            let mut z = import_tabelle::vorschlag(&t);
            if let Some(r) = rolle {
                z.standard_rolle = r;
            }
            let spalten: Vec<String> = z
                .spalten
                .iter()
                .enumerate()
                .filter(|(_, s)| **s != import_tabelle::Spalte::Ohne)
                .map(|(i, s)| format!("{} {}", import_tabelle::buchstabe(i), s.name()))
                .collect();
            println!(
                "Spalten: {}; Daten ab Zeile {}",
                spalten.join(", "),
                t.zeilen.get(z.kopf).map_or(0, |zeile| zeile.nr)
            );
            let regeln = projekt.zuordnungsregeln()?;
            let eintraege =
                import_tabelle::eintraege_mit(&t, &z, &regeln).map_err(anyhow::Error::msg)?;
            let quelle = kern::NeueQuelle {
                titel,
                typ: None,
                signatur,
                archiv,
                von,
                bis,
                bearbeitung,
            };
            let ergebnis = import_tabelle::speichern(&mut projekt, &quelle, zaehlung, &eintraege)?;
            println!(
                "{}: {} Fundstellen, {} zu prüfen · Häuser: {} · Personen: {}",
                quelle.titel,
                ergebnis.fundstellen,
                ergebnis.pruefen,
                ergebnis.haeuser,
                ergebnis.personen
            );
        }
        Befehl::Zaehlung {
            datei,
            name,
            von,
            bis,
            quellen,
        } => {
            let mut projekt = oeffnen(&datei, name.is_some())?;
            if let Some(name) = name {
                let z = projekt.zaehlung_anlegen(&name, von, bis)?;
                let alle = projekt.quellen_info()?;
                for q in &quellen {
                    let treffer = alle
                        .iter()
                        .find(|i| i.signatur.as_deref() == Some(q.as_str()) || i.titel == *q)
                        .with_context(|| format!("Keine Quelle mit Signatur oder Titel „{q}“."))?;
                    projekt.quelle_verschieben(treffer.id, z)?;
                }
            }
            for z in projekt.zaehlungen()? {
                let zeit = match (z.von, z.bis) {
                    (Some(a), Some(b)) => format!(" ({a}–{b})"),
                    (Some(a), None) => format!(" (ab {a})"),
                    _ => String::new(),
                };
                println!(
                    "{}{zeit}: {} Quellen, {} Häuser",
                    z.name, z.quellen, z.haeuser
                );
            }
        }
        Befehl::Karte {
            datei,
            plan: grundlage,
            name,
            zaehlung,
            jahr,
            herkunft,
        } => {
            let mut projekt = oeffnen(&datei, true)?;
            let z = projekt
                .zaehlungen()?
                .into_iter()
                .find(|z| z.name == zaehlung)
                .with_context(|| format!("Keine Zählung „{zaehlung}“."))?;
            let unlesbar = || format!("{} lässt sich nicht lesen.", grundlage.display());
            let plan = kern::NeuerPlan {
                name,
                zaehlung_id: z.id,
                jahr,
                herkunft,
                ..Default::default()
            };
            let a = if kern::karte::ist_bild(&grundlage) {
                let bild = std::fs::read(&grundlage).with_context(unlesbar)?;
                projekt.plan_importieren_bild(&plan, &bild)?
            } else {
                let svg = std::fs::read_to_string(&grundlage).with_context(unlesbar)?;
                projekt.plan_importieren_svg(&plan, &svg)?
            };
            println!(
                "{}: {} Flächen, {} Hausnummern erkannt ({})",
                plan.name.trim(),
                a.flaechen,
                a.nummern,
                z.name
            );
            println!("Passt: {}", a.zugeordnet);
            println!(
                "Nur im Plan ({}): {}",
                a.nur_im_plan.len(),
                a.nur_im_plan.join(", ")
            );
            println!(
                "Nur im Projekt ({}): {}",
                a.nur_im_projekt.len(),
                a.nur_im_projekt.join(", ")
            );
            if !a.unklar.is_empty() {
                println!("Unklar: {}", a.unklar.join(" · "));
            }
        }
        Befehl::Karten { datei } => {
            let projekt = Projekt::oeffnen_lesend(&datei)?;
            let plaene = projekt.plaene()?;
            for p in &plaene {
                let jahr = p.jahr.map(|j| format!("{j}, ")).unwrap_or_default();
                println!(
                    "{} ({jahr}{}): {} Flächen, {} mit Haus",
                    p.name, p.zaehlung, p.flaechen, p.zugeordnet
                );
            }
            if plaene.is_empty() {
                println!("Noch keine Karte im Projekt.");
            }
        }
        Befehl::Zuordnen { datei, alt, neu } => {
            let mut projekt = oeffnen(&datei, true)?;
            let finde = |name: &str| -> Result<i64> {
                projekt
                    .zaehlungen()?
                    .into_iter()
                    .find(|z| z.name == name)
                    .map(|z| z.id)
                    .with_context(|| format!("Keine Zählung „{name}“."))
            };
            let (a, n) = (finde(&alt)?, finde(&neu)?);
            let vorschlaege = projekt.zuordnung_vorschlagen(a, n)?;
            for v in &vorschlaege {
                println!("{} → {}  ({})", v.alt, v.neu, v.belege.join(", "));
            }
            let neu_gespeichert = projekt.vorschlaege_speichern(a, n, &vorschlaege)?;
            println!(
                "{} Paare gefunden, {neu_gespeichert} Vorschläge gespeichert (Status „vorschlag“, in der App zu bestätigen)",
                vorschlaege.len()
            );
        }
        Befehl::Werte {
            datei,
            nr,
            zaehlung,
        } => {
            let projekt = Projekt::oeffnen_lesend(&datei)?;
            let h = haus_in_zaehlung(&projekt, &nr, zaehlung)?;
            let w = kern::wertgeschichte(&h);
            println!("Haus {} ({})", h.nr, h.zaehlung);
            if w.ist_leer() {
                println!("keine Gebäude");
                return Ok(());
            }
            let zelle = |werte: &[kern::gebaeude::Schaetzung]| -> String {
                werte
                    .iter()
                    .map(|s| {
                        let ki = if s.lesepult_offen {
                            " (offen im Lesepult)".to_string()
                        } else {
                            stand(s.pruefstand)
                        };
                        match (s.wert, &s.text) {
                            (Some(w), _) => format!("{w}{ki}"),
                            (None, Some(t)) => format!("„{t}“{ki}"),
                            (None, None) => format!("?{ki}"),
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" → ")
            };
            print!("{:<24}", "");
            for q in &w.quellen {
                print!("{:>16}", q.name);
            }
            println!();
            for z in &w.zeilen {
                print!("{:<24}", z.gebaeude);
                for c in &z.werte {
                    print!("{:>16}", if c.is_empty() { "·".into() } else { zelle(c) });
                }
                println!();
            }
            print!("{:<24}", "Summe");
            for q in &w.quellen {
                let mut t = q
                    .summe
                    .iter()
                    .map(i64::to_string)
                    .collect::<Vec<_>>()
                    .join(" → ");
                if !q.vollstaendig {
                    t.push_str(" *");
                }
                print!("{t:>16}");
            }
            println!();
        }
        Befehl::Folge {
            datei,
            nr,
            zaehlung,
        } => {
            let projekt = Projekt::oeffnen_lesend(&datei)?;
            let h = haus_in_zaehlung(&projekt, &nr, zaehlung)?;
            println!("Haus {} ({})", h.nr, h.zaehlung);
            let folge = h.besitzerfolge();
            let stufen = kern::folge::stufen(&folge);
            for stufe in &stufen {
                let b = &stufe[0];
                let jahre = match (b.ab, b.bis, b.genannt, b.zeitraum_quellen) {
                    (Some(x), Some(y), _, _) => format!("{x}–{y}"),
                    (Some(x), None, _, _) => format!("ab {x}"),
                    (None, Some(y), _, _) => format!("bis {y}"),
                    (None, None, Some((x, y)), _) => format!("genannt {x}–{y}"),
                    (None, None, None, _) if b.nachfolger => "Nachfolger, ohne Jahr".into(),
                    (None, None, None, Some((x, y))) => format!("(Quellen {x}–{y})"),
                    _ => String::new(),
                };
                let namen: Vec<String> = stufe
                    .iter()
                    .map(|b| {
                        if b.berufe.is_empty() {
                            b.name.clone()
                        } else {
                            format!("{}, {}", b.name, b.berufe.join(", "))
                        }
                    })
                    .collect();
                let belege: Vec<String> = stufe
                    .iter()
                    .flat_map(|b| &b.belege)
                    .map(|x| {
                        let mut s = x.quelle.clone();
                        if let Some(als) = &x.als {
                            s.push_str(&format!(" als {als}"));
                        }
                        if x.rolle != "Besitzer" {
                            s.push_str(&format!(" {}", x.rolle));
                        }
                        if let Some(j) = x.jahr {
                            s.push_str(&format!(" {j}"));
                        }
                        if x.lesepult_offen {
                            s.push_str(" (offen im Lesepult)");
                        } else {
                            s.push_str(&stand(x.pruefstand));
                        }
                        s
                    })
                    .collect();
                let nun = if b.nachfolger { "nun " } else { "" };
                println!(
                    "{jahre:<22} {nun}{}  [{}]",
                    namen.join(" und "),
                    belege.join("; ")
                );
            }
            println!("{} Besitzer in {} Stufen", folge.len(), stufen.len());
        }
        Befehl::Pruefen {
            datei, arten: true, ..
        } => {
            let projekt = Projekt::oeffnen_lesend(&datei)?;
            let gruppen = projekt.pruefgruppen(None)?;
            for g in &gruppen {
                let regeln: Vec<&str> = kern::PruefRegel::fuer(&g.art)
                    .iter()
                    .map(|r| r.name().de)
                    .collect();
                println!(
                    "{:>5}  {} ({} Untergruppen; Regeln: {})",
                    g.anzahl,
                    g.art,
                    g.untergruppen.len(),
                    regeln.join(", ")
                );
                for u in g.untergruppen.iter().take(5) {
                    println!(
                        "{:>11}  {} – z. B. {}",
                        u.anzahl,
                        u.detail.as_deref().unwrap_or("(ohne Einzelheit)"),
                        u.beispiele.join(" · ")
                    );
                }
                if g.untergruppen.len() > 5 {
                    println!("{:>11}  …", "");
                }
            }
            println!("{} Arten von Prüfgründen", gruppen.len());
        }
        Befehl::Personen { datei, limit } => {
            let projekt = Projekt::oeffnen_lesend(&datei)?;
            let gruppen = projekt.personen_ueber_haeuser()?;
            let gezeigt = limit.unwrap_or(gruppen.len()).min(gruppen.len());
            for g in &gruppen[..gezeigt] {
                personen_gruppe(g);
            }
            // Bilanz: Gruppen je stärkster Einschätzung
            let mut bilanz: Vec<(&str, usize)> = Vec::new();
            for g in &gruppen {
                let art = g.einschaetzung().map_or("ohne Hinweis", |e| e.art());
                match bilanz.iter_mut().find(|b| b.0 == art) {
                    Some(b) => b.1 += 1,
                    None => bilanz.push((art, 1)),
                }
            }
            let bilanz: Vec<String> = bilanz.iter().map(|(a, n)| format!("{a}: {n}")).collect();
            println!(
                "{} Gruppen, davon {gezeigt} gezeigt ({})",
                gruppen.len(),
                bilanz.join(" · ")
            );
        }
        Befehl::Quelle {
            datei,
            quelle,
            abschrift_von,
            keine_abschrift,
        } => {
            let mut projekt = oeffnen(&datei, abschrift_von.is_some() || keine_abschrift)?;
            let alle = projekt.quellen_info()?;
            let finde = |q: &str| {
                alle.iter()
                    .find(|i| i.signatur.as_deref() == Some(q) || i.titel == q)
                    .with_context(|| format!("Keine Quelle mit Signatur oder Titel „{q}“."))
            };
            let q = finde(&quelle)?;
            if let Some(v) = &abschrift_von {
                let v = finde(v)?;
                let n = projekt.abschrift_setzen(q.id, Some(v.id))?;
                println!(
                    "{} ist Abschrift von {}; {n} Personen zusammengeführt (nur durch die Abschrift doppelt)",
                    q.titel, v.titel
                );
            } else if keine_abschrift {
                projekt.abschrift_setzen(q.id, None)?;
                println!("{} ist keine Abschrift mehr", q.titel);
            } else {
                let vorlage = q
                    .abschrift_von
                    .and_then(|v| alle.iter().find(|x| x.id == v))
                    .map(|v| format!(", Abschrift von {}", v.titel))
                    .unwrap_or_default();
                println!(
                    "{} ({} Fundstellen, {} zu prüfen{vorlage})",
                    q.titel, q.fundstellen, q.pruefen
                );
            }
        }
        Befehl::Regeln { datei, anwenden } => {
            let mut projekt = oeffnen(&datei, anwenden)?;
            if anwenden {
                let b = projekt.regeln_anwenden()?;
                println!(
                    "{} Nennungen mit Folge (gemeinsam, Nachfolger) · {} Zeilen nach Regel erledigt · {} neue Prüfgründe „Genitiv-s?“",
                    b.folgen, b.zeilen_erledigt, b.genitiv
                );
            } else {
                for r in projekt.zuordnungsregeln()?.0 {
                    println!("{:<24} → {}", r.muster, r.bedeutung.name());
                }
            }
        }
        Befehl::Reparieren { datei } => {
            let mut projekt = oeffnen(&datei, true)?;
            let r = projekt.reparieren()?;
            println!(
                "{} Personen getrennt (über Zählungen unter derselben Hausnummer verbunden)",
                r.personen_getrennt
            );
        }
        Befehl::Person { datei, id } => {
            let projekt = Projekt::oeffnen_lesend(&datei)?;
            let a = projekt
                .person_ansicht(id)?
                .with_context(|| format!("Keine Person #{id}."))?;
            println!("{} (#{})", a.name, a.id);
            if !a.berufe.is_empty() {
                println!("Berufe: {}", a.berufe.join(", "));
            }
            if let Some(v) = &a.vater {
                println!("Vater: #{} {}", v.id, v.name);
            }
            if let Some(m) = &a.mutter {
                println!("Mutter: #{} {}", m.id, m.name);
            }
            for s in &a.ehepartner {
                println!("Ehe mit: #{} {}", s.id, s.name);
            }
            for s in &a.kinder {
                println!("Kind: #{} {}", s.id, s.name);
            }
            for h in &a.haeuser {
                match &h.haus {
                    Some(k) => println!("{}", k.bezeichnung()),
                    None => println!("ohne Haus"),
                }
                for n in &h.nennungen {
                    let jahr = match (n.jahr, n.quelle_zeitraum) {
                        (Some(j), _) => j.to_string(),
                        (None, Some((v, b))) if v == b => format!("({v})"),
                        (None, Some((v, b))) => format!("({v}–{b})"),
                        _ => String::new(),
                    };
                    let original = n
                        .name_original
                        .as_ref()
                        .filter(|o| **o != a.name)
                        .map(|o| format!("  als „{o}“"))
                        .unwrap_or_default();
                    let ki = stand(n.pruefstand);
                    println!(
                        "  {jahr:<11} {}, {}  {}{original}{ki}",
                        n.quelle, n.angabe, n.rolle
                    );
                }
            }
        }
        Befehl::Pruefen {
            datei, namen: true, ..
        } => {
            let projekt = Projekt::oeffnen_lesend(&datei)?;
            let gruppen = projekt.aehnliche_namen()?;
            for g in &gruppen {
                let namen: Vec<String> = g
                    .personen
                    .iter()
                    .map(|p| {
                        let zeit = p.zeitraum.map(|z| format!(", {}", z.als_text()));
                        format!(
                            "{} ({}{})",
                            p.name,
                            p.nennungen.len(),
                            zeit.unwrap_or_default()
                        )
                    })
                    .collect();
                let art = match g.art {
                    kern::GruppenArt::VaterSohn { .. } => " [Vater → Sohn?]",
                    kern::GruppenArt::Aehnlich => "",
                };
                println!("{}, Haus {}{art}: {}", g.zaehlung, g.nr, namen.join(" · "));
            }
            println!("{} Gruppen ähnlich geschriebener Personen", gruppen.len());
        }
        Befehl::Pruefen { datei, .. } => {
            let projekt = Projekt::oeffnen_lesend(&datei)?;
            let liste = projekt.pruefliste()?;
            for e in &liste {
                let zeilen = e
                    .zeilen
                    .map(|(v, b)| format!(" (Z. {v}–{b})"))
                    .unwrap_or_default();
                println!("{}, {}{zeilen}: {}", e.quelle, e.angabe, e.pruefgrund);
            }
            println!("{} Fundstellen zu prüfen", liste.len());
        }
        Befehl::Export { datei, ziel } => {
            let projekt = Projekt::oeffnen_lesend(&datei)?;
            let export = projekt.exportieren(&jetzt_utc())?;
            std::fs::write(&ziel, kern::als_json(&export))
                .with_context(|| format!("{} lässt sich nicht schreiben", ziel.display()))?;
            println!(
                "{} Häuser exportiert nach {}",
                export.haeuser.len(),
                ziel.display()
            );
        }
    }
    Ok(())
}

/// Öffnet die Projektdatei zum Schreiben (mit Schema-Umstellung) oder nur zum Lesen: lesende
/// Befehle verändern die Datei nie, auch wenn eine ältere App sie gerade offen hat.
fn oeffnen(datei: &Path, schreiben: bool) -> kern::Result<Projekt> {
    if schreiben {
        let projekt = Projekt::oeffnen(datei)?;
        if let Some(text) = projekt.umstellung_meldung() {
            eprintln!("{text}");
        }
        Ok(projekt)
    } else {
        Projekt::oeffnen_lesend(datei)
    }
}

/// Eine Kandidatengruppe: Kopf mit stärkster Einschätzung, je Person eine Zeile, dann die Hinweise.
fn personen_gruppe(g: &kern::PersonenKandidat) {
    let art = g.einschaetzung().map_or("ohne Hinweis", |e| e.art());
    let haeufig = if g.haeufig() { ", häufiger Name" } else { "" };
    println!(
        "[{art}] {} – Name {}× im Projekt{haeufig}",
        g.personen[0].name, g.haeufigkeit
    );
    for p in &g.personen {
        let haeuser: Vec<String> = p.haeuser.iter().map(|h| h.bezeichnung()).collect();
        let zeit = p.zeitraum.map(|z| z.als_text()).unwrap_or_default();
        println!(
            "  #{} {} · {} · {} · {} · {zeit}",
            p.id,
            p.name,
            haeuser.join(", "),
            p.rollen.join(", "),
            p.quellen.join(", ")
        );
    }
    // die stärksten Paare; bei häufigen Namen sind es sonst Hunderte
    const PAARE: usize = 5;
    for h in g.hinweise.iter().take(PAARE) {
        let texte: Vec<String> = h.einschaetzungen.iter().map(|e| e.als_text()).collect();
        let texte = if texte.is_empty() {
            "ohne Hinweis".to_string()
        } else {
            texte.join("; ")
        };
        println!("  #{} ↔ #{}: {texte}", h.a, h.b);
    }
    if g.hinweise.len() > PAARE {
        println!("  … {} weitere Paare", g.hinweise.len() - PAARE);
    }
}

/// Aktuelle Zeit als RFC 3339 in UTC, z. B. „2026-11-16T10:00:00Z“.
fn jetzt_utc() -> String {
    rfc3339(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs()) as i64,
    )
}

/// Sekunden seit 1970 als RFC 3339 in UTC.
fn rfc3339(sek: i64) -> String {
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

/// Ein Haus in der genannten Zählung, sonst in der ersten, in der es die Nummer gibt.
fn haus_in_zaehlung(
    projekt: &Projekt,
    nr: &str,
    zaehlung: Option<String>,
) -> anyhow::Result<kern::HausAnsicht> {
    let ansicht = match zaehlung {
        Some(name) => {
            let z = projekt
                .zaehlungen()?
                .into_iter()
                .find(|z| z.name == name)
                .with_context(|| format!("Keine Zählung „{name}“."))?;
            projekt.haus_ansicht_in(z.id, nr)?
        }
        None => projekt.haus_ansicht(nr)?,
    };
    ansicht.with_context(|| format!("Kein Haus „{nr}“."))
}

#[cfg(test)]
mod tests {
    use super::rfc3339;

    #[test]
    fn bekannte_zeitpunkte() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(946_684_799), "1999-12-31T23:59:59Z");
        assert_eq!(rfc3339(1_709_251_200), "2024-03-01T00:00:00Z");
        assert_eq!(rfc3339(1_709_164_800), "2024-02-29T00:00:00Z");
    }
}
