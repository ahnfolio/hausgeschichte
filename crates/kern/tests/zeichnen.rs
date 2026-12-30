//! Auf der Karte zeichnen: Grundstücke, Straßen, Häuser und geänderte Formen.

use kern::karte::form::{Eckenzug, Punkt};
use kern::karte::{FlaechenArt, NeuerPlan};
use kern::{NeueFundstelle, NeueQuelle, NeueZeichnung, Projekt, ZeichnungAngaben, ZeichnungArt};

/// Projekt mit der Zählung „Zählung 1817“ und je einer Fundstelle in den Häusern `nummern`.
fn projekt(nummern: &[&str]) -> (tempfile::TempDir, Projekt, i64) {
    let dir = tempfile::tempdir().unwrap();
    let mut p = Projekt::neu(&dir.path().join("a.hausgeschichte")).unwrap();
    let z = p
        .zaehlung_anlegen("Zählung 1817", Some(1817), None)
        .unwrap();
    p.transaktion(|s| {
        let q = s.quelle_anlegen(&NeueQuelle {
            titel: "Brandkataster B VII 4".into(),
            von: Some(1817),
            bis: Some(1871),
            ..Default::default()
        })?;
        s.quelle_in_zaehlung(q, z)?;
        for (i, nr) in nummern.iter().enumerate() {
            let h = s.haus_in(z, nr)?;
            s.fundstelle_anlegen(&NeueFundstelle {
                quelle: q,
                haus: Some(h),
                angabe: format!("S. {}", i + 1),
                originaltext: None,
                zeilen: None,
                pruefgruende: if *nr == "2" {
                    vec!["Name unsicher".into()]
                } else {
                    Vec::new()
                },
                lage: None,
                bemerkung: None,
            })?;
        }
        Ok(())
    })
    .unwrap();
    (dir, p, z)
}

fn plan(name: &str, zaehlung: i64) -> NeuerPlan {
    NeuerPlan {
        name: name.into(),
        zaehlung_id: zaehlung,
        jahr: Some(1833),
        ..Default::default()
    }
}

/// Zwei Häuser (eins in einer verschobenen Gruppe), ein Haus ohne Nummer, Wasser, eine Kirche,
/// eine Linie und Beschriftungen außerhalb der Flächen.
const KLEIN: &str = r##"<?xml version="1.0"?>
<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" viewBox="0 0 200 100">
  <g inkscape:label="Ebene 1" transform="translate(100,0)">
    <path id="a" style="fill:#ff5555" d="M 0,0 H 40 V 40 H 0 Z"/>
    <text x="10" y="25" style="font-size:10px"><tspan x="10" y="25">1</tspan></text>
  </g>
  <path id="b" style="fill:#ff5555" d="m 0,0 40,0 0,40 -40,0 z" transform="matrix(1,0,0,1,10,50)"/>
  <text x="25" y="75" style="font-size:10px">2</text>
  <text x="20" y="30" style="font-size:10px">4 1/2</text>
  <rect id="c" x="150" y="50" width="40" height="40" style="fill:#ff5555"/>
  <text x="160" y="75" style="font-size:10px">4</text>
  <path id="d" d="M 60 50 L 140 50 L 140 90 L 60 90 Z" fill="#78b3b3"/>
  <path id="k" d="M150 0 h 40 v 30 h -40 z" fill="#ffaaaa"/>
  <text x="152" y="20" style="font-size:8px">Kirche</text>
  <path d="M 0 95 L 200 95" style="fill:none;stroke:#000"/>
  <text x="5" y="98" style="font-size:4px">Hauptstraße</text>
</svg>"##;

fn karte() -> (tempfile::TempDir, Projekt, i64) {
    let (d, mut p, z) = projekt(&["1", "2", "5"]);
    let plan = p.plan_importieren_svg(&plan("Testplan", z), KLEIN).unwrap();
    (d, p, plan.plan_id)
}

fn grund(punkte: &[Punkt], haeuser: &[&str]) -> NeueZeichnung {
    NeueZeichnung {
        art: ZeichnungArt::Grundstueck,
        punkte: punkte.to_vec(),
        breiten: Vec::new(),
        angaben: ZeichnungAngaben {
            haeuser: haeuser.iter().map(|h| h.to_string()).collect(),
            ..Default::default()
        },
    }
}

fn strasse(punkte: &[Punkt], breiten: &[f64]) -> NeueZeichnung {
    NeueZeichnung {
        art: ZeichnungArt::Strasse,
        punkte: punkte.to_vec(),
        breiten: breiten.to_vec(),
        angaben: ZeichnungAngaben {
            name: Some(" Hauptstraße ".into()),
            von: Some(1810),
            bis: Some(1850),
            ..Default::default()
        },
    }
}

const FUENFECK: [Punkt; 5] = [
    [10.0, 10.0],
    [50.0, 10.0],
    [60.0, 30.0],
    [50.0, 48.0],
    [10.0, 48.0],
];

fn flaeche(p: &Projekt, plan: i64, nr: &str) -> kern::karte::PlanFlaeche {
    let a = p.plan_ansicht(plan).unwrap().unwrap();
    a.flaechen
        .into_iter()
        .find(|f| f.nr.as_deref() == Some(nr))
        .unwrap()
}

fn zeichnung(p: &Projekt, plan: i64, id: i64) -> kern::Zeichnung {
    let a = p.plan_ansicht(plan).unwrap().unwrap();
    a.zeichnung(id).unwrap().clone()
}

#[test]
fn grundstueck_in_beliebiger_form_mit_haeusern() {
    let (_d, mut p, plan) = karte();
    let id = p
        .zeichnung_anlegen(plan, &grund(&FUENFECK, &["5", "1"]))
        .unwrap();
    let z = zeichnung(&p, plan, id);
    assert_eq!(z.punkte, FUENFECK);
    let nummern: Vec<&str> = z.haeuser.iter().map(|h| h.1.as_str()).collect();
    assert_eq!(nummern, ["1", "5"]);
    assert!(z.gilt(1500), "ohne Jahre immer");
    assert!(z.enthaelt(55.0, 30.0) && !z.enthaelt(58.0, 12.0));

    let falsch = |p: &mut Projekt, n: NeueZeichnung| p.zeichnung_anlegen(plan, &n).unwrap_err();
    falsch(&mut p, grund(&FUENFECK[..2], &[]));
    let gekreuzt = [[70.0, 10.0], [90.0, 30.0], [90.0, 10.0], [70.0, 30.0]];
    assert!(
        falsch(&mut p, grund(&gekreuzt, &[]))
            .to_string()
            .contains("kreuzen")
    );
    let draussen = [[190.0, 10.0], [230.0, 10.0], [190.0, 40.0]];
    assert!(
        falsch(&mut p, grund(&draussen, &[]))
            .to_string()
            .contains("Rand")
    );
    falsch(&mut p, grund(&FUENFECK, &["77"]));
    assert_eq!(
        p.plan_ansicht(plan).unwrap().unwrap().zeichnungen.len(),
        1,
        "Abgelehntes hinterlässt nichts"
    );
}

#[test]
fn nachbarn_teilen_die_grenze() {
    let (_d, mut p, plan) = karte();
    let links = [[10.0, 10.0], [50.0, 10.0], [50.0, 50.0], [10.0, 50.0]];
    let rechts = [[50.0, 20.0], [90.0, 20.0], [90.0, 50.0], [50.0, 50.0]];
    let l = p.zeichnung_anlegen(plan, &grund(&links, &[])).unwrap();
    let r = p.zeichnung_anlegen(plan, &grund(&rechts, &[])).unwrap();
    // die Ecke (50, 20) des neuen Nachbarn liegt nun auch in der Grenze des linken
    let lz = zeichnung(&p, plan, l);
    let ecke = lz.punkte.iter().position(|q| *q == [50.0, 20.0]).unwrap();
    p.grundstueck_ecke(
        l,
        Eckenzug::Verschieben {
            ecke,
            nach: [55.0, 22.0],
        },
    )
    .unwrap();
    assert!(zeichnung(&p, plan, l).punkte.contains(&[55.0, 22.0]));
    assert!(zeichnung(&p, plan, r).punkte.contains(&[55.0, 22.0]));
    // Als Ganzes verschoben löst sich ein Grundstück vom Nachbarn
    p.zeichnung_verschieben(r, [5.0, 0.0]).unwrap();
    assert!(zeichnung(&p, plan, l).punkte.contains(&[55.0, 22.0]));
    assert!(zeichnung(&p, plan, r).punkte.contains(&[60.0, 22.0]));
    // An eine Kante gezogen gehört die Ecke danach auch dem Nachbarn
    let ecke = zeichnung(&p, plan, r)
        .punkte
        .iter()
        .position(|q| *q == [60.0, 22.0])
        .unwrap();
    let nach = [30.0, 10.0];
    p.grundstueck_ecke(r, Eckenzug::Verschieben { ecke, nach })
        .unwrap();
    assert!(zeichnung(&p, plan, l).punkte.contains(&nach));
    // Unter drei Ecken geht es nicht
    let d = p
        .zeichnung_anlegen(
            plan,
            &grund(&[[100.0, 60.0], [120.0, 60.0], [110.0, 80.0]], &[]),
        )
        .unwrap();
    assert!(
        p.grundstueck_ecke(d, Eckenzug::Loeschen { ecke: 0 })
            .is_err()
    );
}

#[test]
fn strasse_mit_verschiedenen_breiten_und_jahren() {
    let (_d, mut p, plan) = karte();
    let punkte = [[10.0, 45.0], [60.0, 47.0], [120.0, 45.0]];
    let id = p
        .zeichnung_anlegen(plan, &strasse(&punkte, &[4.0, 10.0, 6.0]))
        .unwrap();
    let z = zeichnung(&p, plan, id);
    assert_eq!(z.breiten, [4.0, 10.0, 6.0]);
    assert_eq!(z.name.as_deref(), Some("Hauptstraße"));
    assert!(z.enthaelt(60.0, 51.0), "in der Mitte breiter");
    assert!(!z.enthaelt(10.5, 49.0), "am Anfang schmal");
    assert!(!z.gilt(1809) && z.gilt(1810) && z.gilt(1849) && !z.gilt(1850));

    p.strasse_formen(id, &punkte[..2], &[4.0, 12.0]).unwrap();
    assert_eq!(zeichnung(&p, plan, id).breiten, [4.0, 12.0]);
    assert!(p.strasse_formen(id, &punkte, &[4.0, 0.0, 4.0]).is_err());
    assert!(p.strasse_formen(id, &punkte[..1], &[4.0]).is_err());
    let mut a = z.angaben();
    a.bis = Some(1810);
    assert!(p.zeichnung_angaben(id, &a).is_err(), "seit = bis");
    a.bis = None;
    a.haeuser = vec!["1".into()];
    assert!(
        p.zeichnung_angaben(id, &a).is_err(),
        "Straße hat keine Häuser"
    );
    a.haeuser.clear();
    a.name = Some("  ".into());
    p.zeichnung_angaben(id, &a).unwrap();
    let z = zeichnung(&p, plan, id);
    assert_eq!((z.name, z.bis), (None, None));
    p.zeichnung_loeschen(id).unwrap();
    assert!(p.zeichnung_loeschen(id).is_err());
}

#[test]
fn form_aus_dem_plan_aendern_und_zurueck() {
    let (_d, mut p, plan) = karte();
    let f = flaeche(&p, plan, "1");
    let ecken = f.ecken();
    assert_eq!(ecken[0].len(), 4);
    let mut neu = ecken.clone();
    neu[0][1] = [145.0, 5.0];
    p.flaeche_formen(f.id, &neu).unwrap();
    let g = flaeche(&p, plan, "1");
    assert!(g.pfad_plan.is_some());
    assert!(g.enthaelt(142.0, 10.0));
    p.flaeche_verschieben(f.id, [3.0, 2.0]).unwrap();
    let g = flaeche(&p, plan, "1");
    assert_eq!(g.mitte(), [f.mitte()[0] + 3.0, f.mitte()[1] + 2.0]);
    p.flaeche_wie_im_plan(f.id).unwrap();
    assert_eq!(flaeche(&p, plan, "1"), f);
    assert!(p.flaeche_verschieben(f.id, [500.0, 0.0]).is_err());
}

#[test]
fn mehrere_nummern_in_einer_flaeche_wandern_gemeinsam() {
    let (_d, mut p, plan) = karte();
    let eins = flaeche(&p, plan, "1");
    p.haus_setzen(plan, "5", 130.0, 30.0).unwrap();
    let vorher = flaeche(&p, plan, "5");
    p.flaeche_verschieben(eins.id, [2.0, 2.0]).unwrap();
    let (e, f) = (flaeche(&p, plan, "1"), flaeche(&p, plan, "5"));
    assert_eq!(e.pfad, f.pfad);
    assert_eq!(
        f.mitte(),
        [vorher.mitte()[0] + 2.0, vorher.mitte()[1] + 2.0]
    );
    p.flaeche_wie_im_plan(f.id).unwrap();
    assert_eq!(flaeche(&p, plan, "1").pfad, eins.pfad);
    assert_eq!(flaeche(&p, plan, "5"), vorher);
    // auch nach einer Änderung dazugesetzte Nummern kehren mit zurück
    p.flaeche_verschieben(eins.id, [-50.0, 0.0]).unwrap();
    p.haus_setzen(plan, "2", 80.0, 10.0).unwrap();
    p.flaeche_wie_im_plan(eins.id).unwrap();
    let a = p.plan_ansicht(plan).unwrap().unwrap();
    let zwei = a
        .flaechen
        .iter()
        .find(|f| f.nr.as_deref() == Some("2") && f.pfad == eins.pfad)
        .unwrap();
    assert!(zwei.enthaelt(zwei.mitte()[0], zwei.mitte()[1]));
    p.flaeche_angaben(f.id, Some("5"), Some("Schule")).unwrap();
    assert_eq!(flaeche(&p, plan, "1").name.as_deref(), Some("Schule"));
    assert!(p.flaeche_angaben(f.id, Some("1"), None).is_err(), "doppelt");
    p.flaeche_loeschen(f.id).unwrap();
    assert_eq!(flaeche(&p, plan, "1").pfad, eins.pfad, "die Form bleibt");
    p.flaeche_angaben(eins.id, None, None).unwrap();
    let a = p.plan_ansicht(plan).unwrap().unwrap();
    assert_eq!(a.flaeche(eins.id).unwrap().haus_id, None);
    let wasser = a
        .flaechen
        .iter()
        .find(|f| f.art == FlaechenArt::Wasser)
        .unwrap()
        .id;
    assert!(p.flaeche_angaben(wasser, Some("1"), None).is_err());
    p.flaeche_angaben(wasser, None, Some("Dorfbach")).unwrap();
}

#[test]
fn haus_zeichnen_ersetzt_den_punkt() {
    let (_d, mut p, plan) = karte();
    p.haus_setzen(plan, "5", 20.0, 20.0).unwrap();
    let ring = [[12.0, 12.0], [40.0, 12.0], [40.0, 30.0], [26.0, 30.0]];
    let id = p.haus_zeichnen(plan, &ring, Some("5")).unwrap();
    let a = p.plan_ansicht(plan).unwrap().unwrap();
    let fuenf: Vec<_> = a
        .flaechen
        .iter()
        .filter(|f| f.nr.as_deref() == Some("5"))
        .collect();
    assert_eq!(fuenf.len(), 1);
    assert_eq!((fuenf[0].id, fuenf[0].art), (id, FlaechenArt::Haus));
    assert!(fuenf[0].gezeichnet && fuenf[0].von_hand());
    assert_eq!(fuenf[0].ecken(), [ring.to_vec()]);
    let [x, y] = fuenf[0].mitte();
    assert!(fuenf[0].enthaelt(x, y));
    let mut neu = vec![ring.to_vec()];
    neu[0][3] = [20.0, 34.0];
    p.flaeche_formen(id, &neu).unwrap();
    assert_eq!(
        flaeche(&p, plan, "5").pfad_plan,
        None,
        "selbst Gezeichnetes hat keine Form im Plan"
    );
    assert_eq!(
        a.haeuser_in(&[[0.0, 0.0], [90.0, 0.0], [90.0, 90.0], [0.0, 90.0]]),
        ["2", "5"]
    );
    // Ein Punkt lässt sich verschieben, aber nicht formen
    let (_d2, mut p, plan) = karte();
    p.haus_setzen(plan, "5", 20.0, 20.0).unwrap();
    let f = flaeche(&p, plan, "5");
    p.flaeche_verschieben(f.id, [4.0, 4.0]).unwrap();
    assert_eq!(flaeche(&p, plan, "5").mitte(), [24.0, 24.0]);
    assert!(p.flaeche_formen(f.id, &neu).is_err());
}

#[test]
fn schon_gekreuzte_formen_bleiben_aenderbar() {
    let (_d, mut p, z) = projekt(&["1"]);
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">
      <path d="M -5 10 L 40 40 L 40 10 L -5 40 Z" fill="#ff5555"/>
      <text x="36" y="26" style="font-size:3px">1</text></svg>"##;
    let plan = p
        .plan_importieren_svg(&plan("Schief", z), svg)
        .unwrap()
        .plan_id;
    let f = p.plan_ansicht(plan).unwrap().unwrap().flaechen[0].clone();
    let mut e = f.ecken();
    let i = e[0].iter().position(|q| *q == [40.0, 40.0]).unwrap();
    e[0][i] = [45.0, 45.0];
    p.flaeche_formen(f.id, &e).unwrap();
}

#[test]
fn aufraeumen_und_export_kennen_die_zeichnungen() {
    let (_d, mut p, plan) = karte();
    let id = p
        .zeichnung_anlegen(plan, &grund(&FUENFECK, &["5"]))
        .unwrap();
    p.zeichnung_anlegen(plan, &strasse(&[[10.0, 60.0], [90.0, 60.0]], &[3.0, 5.0]))
        .unwrap();
    // Die Fundstelle von Haus 5 geht, das Haus bleibt, weil sein Grundstück es nennt
    let f = p.haus_ansicht("5").unwrap().unwrap().quellen[0].fundstellen[0].id;
    p.fundstelle_loeschen(f).unwrap();
    assert_eq!(zeichnung(&p, plan, id).haeuser.len(), 1);
    let e = p.exportieren("jetzt").unwrap();
    let z = &e.plaene[0].zeichnungen;
    assert_eq!(z.len(), 2);
    assert_eq!(z[1].breiten, [3.0, 5.0]);
}
