//! Karten: SVG-Plan importieren, Hausnummern den Flächen zuordnen, Abgleich mit dem Projekt.

use std::path::PathBuf;

use kern::karte::{FlaechenArt, NeuerPlan};
use kern::{NeueFundstelle, NeueQuelle, Projekt};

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

#[test]
fn import_ordnet_nummern_den_flaechen_zu() {
    let (_d, mut p, z) = projekt(&["1", "2", "5"]);
    let imp = p.plan_importieren_svg(&plan("Testplan", z), KLEIN).unwrap();
    assert_eq!(imp.nummern, 3, "1, 2 und 4");
    assert_eq!(imp.zugeordnet, 2);
    assert_eq!(imp.nur_im_plan, ["4"]);
    assert_eq!(imp.nur_im_projekt, ["5"]);
    // „4 1/2“ steht in keiner Fläche: Die Fläche (0..40) liegt verschoben bei 100..140
    assert_eq!(imp.unklar, ["4 ½ (in keiner Fläche)"]);

    let a = p.plan_ansicht(imp.plan_id).unwrap().unwrap();
    assert_eq!(a.plan.name, "Testplan");
    assert_eq!(a.plan.jahr, Some(1833));
    assert_eq!(a.plan.zaehlung, "Zählung 1817");
    assert_eq!(a.rahmen, [0.0, 0.0, 200.0, 100.0]);
    let nr = |n: &str| {
        a.flaechen
            .iter()
            .find(|f| f.nr.as_deref() == Some(n))
            .unwrap()
    };
    assert_eq!(nr("1").art, FlaechenArt::Haus);
    assert_eq!(nr("1").kennung.as_deref(), Some("a"));
    assert_eq!(nr("2").kennung.as_deref(), Some("b"));
    assert!(nr("2").pruefen, "Haus 2 hat eine Fundstelle zu prüfen");
    assert_eq!(nr("1").fundstellen, 1);
    let vier = a
        .flaechen
        .iter()
        .find(|f| f.beschriftung.as_deref() == Some("4"))
        .unwrap();
    assert_eq!(vier.haus_id, None, "4 gibt es im Projekt nicht");
    let art = |k: &str| {
        a.flaechen
            .iter()
            .find(|f| f.kennung.as_deref() == Some(k))
            .unwrap()
    };
    assert_eq!(
        art("c").art,
        FlaechenArt::Haus,
        "gleiche Farbe wie die Häuser"
    );
    assert_eq!(art("d").art, FlaechenArt::Wasser);
    assert_eq!(art("k").art, FlaechenArt::Gebaeude);
    assert_eq!(art("k").beschriftung.as_deref(), Some("Kirche"));
    assert_eq!(art("k").name.as_deref(), Some("Kirche"));
    assert_eq!(
        a.flaechen.len(),
        5,
        "die Linie ohne Füllung ist keine Fläche"
    );
    assert!(a.beschriftungen.iter().any(|b| b.text == "Hauptstraße"));

    let liste = p.plaene().unwrap();
    assert_eq!(liste.len(), 1);
    assert_eq!(liste[0].flaechen, 5);
    assert_eq!(liste[0].zugeordnet, 2);
}

#[test]
fn flaeche_unter_dem_punkt_mit_transform() {
    let (_d, mut p, z) = projekt(&["1", "2"]);
    let imp = p.plan_importieren_svg(&plan("Testplan", z), KLEIN).unwrap();
    let a = p.plan_ansicht(imp.plan_id).unwrap().unwrap();
    let bei = |x, y| a.flaeche_bei(x, y).map(|f| f.kennung.clone().unwrap());
    assert_eq!(bei(120.0, 20.0).as_deref(), Some("a"), "Gruppe verschoben");
    assert_eq!(bei(20.0, 20.0), None, "dort lag a ohne Transform");
    assert_eq!(bei(30.0, 70.0).as_deref(), Some("b"), "matrix()");
    assert_eq!(bei(100.0, 70.0), None, "Wasser nimmt keinen Klick an");
}

#[test]
fn gedrehte_beschriftung_und_zwei_nummern_in_einer_flaeche() {
    let (_d, mut p, z) = projekt(&["7", "8"]);
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">
      <path id="doppel" d="M 20 10 L 60 10 L 60 35 L 20 35 Z" fill="#f55"/>
      <text x="20" y="-30" transform="rotate(90)" style="font-size:10px">7</text>
      <text x="45" y="30" style="font-size:10px">8</text>
    </svg>"##;
    let imp = p.plan_importieren_svg(&plan("Gedreht", z), svg).unwrap();
    assert_eq!(imp.nummern, 2);
    assert_eq!(imp.zugeordnet, 2);
    let a = p.plan_ansicht(imp.plan_id).unwrap().unwrap();
    assert_eq!(a.flaechen.len(), 2, "eine Fläche je Nummer, gleiche Form");
    assert!(
        a.flaechen
            .iter()
            .all(|f| f.kennung.as_deref() == Some("doppel"))
    );
    // der Punkt nahe der Beschriftung entscheidet
    assert_eq!(a.flaeche_bei(30.0, 20.0).unwrap().nr.as_deref(), Some("7"));
    assert_eq!(a.flaeche_bei(55.0, 25.0).unwrap().nr.as_deref(), Some("8"));
}

#[test]
fn bruchnummern_in_der_zaehlung_des_plans() {
    let (_d, mut p, z) = projekt(&["101 ½", "207 ⅓"]);
    // dieselbe Nummer in einer anderen Zählung darf nicht zählen
    let andere = p.zaehlung_anlegen("Hausnummern 1796", None, None).unwrap();
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 50">
      <rect x="0" y="0" width="45" height="45" fill="red"/>
      <text x="5" y="25" font-size="8">101 1/2</text>
      <rect x="50" y="0" width="45" height="45" fill="red"/>
      <text x="55" y="25" font-size="8">207 1/3</text>
    </svg>"##;
    let imp = p.plan_importieren_svg(&plan("Brüche", z), svg).unwrap();
    assert_eq!(imp.zugeordnet, 2, "{imp:?}");
    let imp = p
        .plan_importieren_svg(&plan("Brüche alt", andere), svg)
        .unwrap();
    assert_eq!(imp.zugeordnet, 0);
    assert_eq!(imp.nur_im_plan, ["101 ½", "207 ⅓"]);
}

#[test]
fn flaeche_von_hand_zuordnen() {
    let (_d, mut p, z) = projekt(&["1", "2", "5"]);
    let imp = p.plan_importieren_svg(&plan("Testplan", z), KLEIN).unwrap();
    let a = p.plan_ansicht(imp.plan_id).unwrap().unwrap();
    let c = a
        .flaechen
        .iter()
        .find(|f| f.kennung.as_deref() == Some("c"))
        .unwrap()
        .id;
    let haus = p.flaeche_zuordnen_nummer(c, "5").unwrap();
    assert_eq!(p.haus_id(z, "5").unwrap(), Some(haus));
    let a = p.plan_ansicht(imp.plan_id).unwrap().unwrap();
    let f = a.flaechen.iter().find(|f| f.id == c).unwrap();
    assert_eq!(f.nr.as_deref(), Some("5"));
    assert_eq!(p.flaechen_des_hauses(haus).unwrap(), [(imp.plan_id, c)]);
    let abgleich = p.plan_abgleich(imp.plan_id).unwrap();
    assert!(abgleich.nur_im_projekt.is_empty());
    assert_eq!(abgleich.zugeordnet, 3);

    let fehler = p.flaeche_zuordnen_nummer(c, "99").unwrap_err().to_string();
    assert!(
        fehler.contains("99") && fehler.contains("Zählung 1817"),
        "{fehler}"
    );
    // ein Haus einer anderen Zählung passt nicht zum Plan
    let andere = p.zaehlung_anlegen("Hausnummern 1796", None, None).unwrap();
    let fremd = p.transaktion(|s| s.haus_in(andere, "1")).unwrap();
    assert!(p.flaeche_zuordnen(c, Some(fremd.0)).is_err());
    // Zuordnung lösen
    p.flaeche_zuordnen(c, None).unwrap();
    assert_eq!(p.plan_abgleich(imp.plan_id).unwrap().nur_im_projekt, ["5"]);
}

#[test]
fn haus_mit_flaeche_bleibt_beim_aufraeumen() {
    let (_d, mut p, z) = projekt(&["1", "2"]);
    let imp = p.plan_importieren_svg(&plan("Testplan", z), KLEIN).unwrap();
    // die einzige Fundstelle von Haus 1 löschen: das Haus bleibt, weil der Plan es zeigt
    let haus = p.haus_id(z, "1").unwrap().unwrap();
    let ansicht = p.haus_ansicht_in(z, "1").unwrap().unwrap();
    let f = ansicht.quellen[0].fundstellen[0].id;
    p.fundstelle_loeschen(f).unwrap();
    assert_eq!(p.haus_id(z, "1").unwrap(), Some(haus));
    let a = p.plan_ansicht(imp.plan_id).unwrap().unwrap();
    let eins = a
        .flaechen
        .iter()
        .find(|f| f.nr.as_deref() == Some("1"))
        .unwrap();
    assert_eq!(eins.fundstellen, 0);
}

/// `None` im öffentlichen Repo: Der Plan liegt nur im privaten.
fn echter_plan() -> Option<String> {
    let pfad =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/daten/hausnummernplan-1833.svg");
    std::fs::read_to_string(pfad).ok()
}

#[test]
fn zellinger_plan_von_1833() {
    let Some(svg) = echter_plan() else {
        return;
    };
    let (_d, mut p, z) = projekt(&["1", "148", "158", "278", "279", "374 b", "999"]);
    let imp = p
        .plan_importieren_svg(&plan("Hausnummernplan 1833", z), &svg)
        .unwrap();
    // 376 Nummern-Beschriftungen, davon 371 verschiedene; „108 a-b“ ist keine Hausnummer
    assert_eq!(imp.nummern, 371, "{:?}", imp.unklar);
    assert_eq!(imp.unklar, ["108 a-b"]);
    assert_eq!(
        imp.zugeordnet, 5,
        "1 ist nur als Mühle am Rand genannt, 999 fehlt"
    );
    assert_eq!(imp.nur_im_projekt, ["1", "999"]);
    assert_eq!(imp.nur_im_plan.len(), 371 - 5);

    let a = p.plan_ansicht(imp.plan_id).unwrap().unwrap();
    let anzahl = |art| a.flaechen.iter().filter(|f| f.art == art).count();
    assert_eq!(anzahl(FlaechenArt::Wasser), 12);
    assert_eq!(
        anzahl(FlaechenArt::Gebaeude),
        7,
        "Kirche, Rathaus, Schule …"
    );
    // die Kirche hat einen Namen und eine Hausnummer
    let kirche = a
        .flaechen
        .iter()
        .find(|f| f.name.as_deref() == Some("Kirche"))
        .unwrap();
    assert_eq!(kirche.art, FlaechenArt::Gebaeude);
    assert_eq!(kirche.beschriftung.as_deref(), Some("214"));
    // 148 steht über einer braunen Fläche, gehört aber zum roten Haus darüber
    let f148 = a
        .flaechen
        .iter()
        .find(|f| f.nr.as_deref() == Some("148"))
        .unwrap();
    assert_eq!(f148.kennung.as_deref(), Some("path3351"));
    // 278 und 279 teilen sich eine Fläche
    let f278 = a
        .flaechen
        .iter()
        .find(|f| f.nr.as_deref() == Some("278"))
        .unwrap();
    let f279 = a
        .flaechen
        .iter()
        .find(|f| f.nr.as_deref() == Some("279"))
        .unwrap();
    assert_eq!(f278.kennung, f279.kennung);
    assert_ne!(f278.haus_id, f279.haus_id);
    assert!(
        a.beschriftungen
            .iter()
            .any(|b| b.text == "Würzburger Straße")
    );
    assert_eq!(a.rahmen, [0.0, 0.0, 3326.23, 3184.8087]);
}

// ---------- Häuser von Hand setzen ----------

/// Testplan mit Haus 1 und 2 im Plan; 5, 6 und 7 fehlen darin.
fn testplan() -> (tempfile::TempDir, Projekt, i64) {
    let (d, mut p, z) = projekt(&["1", "2", "5", "6", "7"]);
    let imp = p.plan_importieren_svg(&plan("Testplan", z), KLEIN).unwrap();
    (d, p, imp.plan_id)
}

fn flaeche_von(p: &Projekt, plan: i64, id: i64) -> kern::PlanFlaeche {
    let a = p.plan_ansicht(plan).unwrap().unwrap();
    a.flaeche(id).expect("Fläche im Plan").clone()
}

#[test]
fn freie_stelle_und_wasser_bekommen_einen_punkt() {
    let (_d, mut p, plan) = testplan();
    // 100,70 liegt im Wasser, 80,20 auf leerem Papier
    for (nr, x, y) in [("5", 100.0, 70.0), ("6", 80.0, 20.0)] {
        let id = p.haus_setzen(plan, nr, x, y).unwrap();
        let f = flaeche_von(&p, plan, id);
        assert_eq!(f.art, FlaechenArt::Punkt);
        assert_eq!(f.nr.as_deref(), Some(nr));
        assert!(f.von_hand());
        assert_eq!(f.mitte(), [x, y]);
        // 0,3 × 40, die Kantenlänge der Häuser im Testplan
        assert!((f.umriss[2] - f.umriss[0] - 24.0).abs() < 0.1, "{f:?}");
        let a = p.plan_ansicht(plan).unwrap().unwrap();
        assert_eq!(a.flaeche_bei(x, y).map(|f| f.id), Some(id));
    }
    assert_eq!(p.plan_abgleich(plan).unwrap().nur_im_projekt, ["7"]);
    assert_eq!(p.plan_abgleich(plan).unwrap().nur_im_plan, ["4"]);
}

#[test]
fn weitere_nummern_teilen_sich_die_flaeche_ohne_sich_zu_verdecken() {
    let (_d, mut p, plan) = testplan();
    let eins = {
        let a = p.plan_ansicht(plan).unwrap().unwrap();
        let f = a.flaechen.iter().find(|f| f.nr.as_deref() == Some("1"));
        f.unwrap().clone()
    };
    let [x, y] = eins.mitte();
    // zweimal genau auf die vorhandene Nummer
    let fuenf = p.haus_setzen(plan, "5", x, y).unwrap();
    let sechs = p.haus_setzen(plan, "6", x, y).unwrap();
    let fuenf = flaeche_von(&p, plan, fuenf);
    let sechs = flaeche_von(&p, plan, sechs);
    assert_eq!(fuenf.pfad, eins.pfad);
    assert_eq!(fuenf.art, FlaechenArt::Haus);
    assert!(fuenf.von_hand() && sechs.von_hand() && !eins.von_hand());
    for (a, b) in [(&eins, &fuenf), (&eins, &sechs), (&fuenf, &sechs)] {
        assert!((a.mitte()[1] - b.mitte()[1]).abs() >= 12.0, "{a:?} {b:?}");
    }
    let a = p.plan_ansicht(plan).unwrap().unwrap();
    for f in [&eins, &fuenf] {
        let [x, y] = f.mitte();
        assert_eq!(a.flaeche_bei(x, y).unwrap().nr, f.nr, "die nähere Nummer");
    }
}

#[test]
fn flaeche_ohne_haus_wird_verknuepft() {
    let (_d, mut p, plan) = testplan();
    let vorher = p.plaene().unwrap()[0].flaechen;
    // Fläche „4“ (150..190, 50..90) hat kein Haus
    let id = p.haus_setzen(plan, "5", 170.0, 70.0).unwrap();
    let f = flaeche_von(&p, plan, id);
    assert_eq!(
        (f.nr.as_deref(), f.beschriftung.as_deref()),
        (Some("5"), Some("4"))
    );
    assert!(f.von_hand());
    assert_eq!(p.plaene().unwrap()[0].flaechen, vorher, "keine neue Fläche");
}

#[test]
fn setzen_lehnt_falsches_ab_und_aendert_nichts() {
    let (_d, mut p, plan) = testplan();
    let vorher = p.plaene().unwrap();
    let fehler = |r: kern::Result<i64>| r.unwrap_err().to_string();
    assert!(fehler(p.haus_setzen(plan, "99", 80.0, 20.0)).contains("99"));
    assert!(fehler(p.haus_setzen(plan, "abc", 80.0, 20.0)).contains("keine Hausnummer"));
    assert!(fehler(p.haus_setzen(plan, "5", 201.0, 20.0)).contains("neben dem Plan"));
    assert!(fehler(p.haus_setzen(plan, "5", f64::NAN, 20.0)).contains("neben dem Plan"));
    assert!(fehler(p.haus_setzen(plan, "1", 120.0, 20.0)).contains("schon"));
    assert!(p.haus_setzen(plan + 1, "5", 80.0, 20.0).is_err());
    assert_eq!(p.plaene().unwrap(), vorher);
}

#[test]
fn wegnehmen_loest_nur_was_von_hand_kam() {
    let (_d, mut p, plan) = testplan();
    let vorher = p.plan_ansicht(plan).unwrap();
    let punkt = p.haus_setzen(plan, "5", 80.0, 20.0).unwrap();
    let dazu = p.haus_setzen(plan, "6", 120.0, 20.0).unwrap();
    let verknuepft = p.haus_setzen(plan, "7", 170.0, 70.0).unwrap();
    for id in [punkt, dazu, verknuepft] {
        p.von_karte_nehmen(id).unwrap();
    }
    assert_eq!(p.plan_ansicht(plan).unwrap(), vorher, "wie nach dem Import");
    let eins = vorher
        .unwrap()
        .flaechen
        .iter()
        .find(|f| f.nr.is_some())
        .unwrap()
        .id;
    let e = p.von_karte_nehmen(eins).unwrap_err().to_string();
    assert!(e.contains("aus dem Plan"), "{e}");
}

// ---------- Bild als Grundlage ----------

fn bild(breite: u32, hoehe: u32, format: image::ImageFormat) -> Vec<u8> {
    let mut aus = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(breite, hoehe, image::Rgb([240, 230, 200]))
        .write_to(&mut aus, format)
        .unwrap();
    aus.into_inner()
}

/// JPEG mit EXIF-Angabe „um 90° gedreht“ (Orientation 6), wie Handys sie schreiben.
fn gedrehtes_foto(breite: u32, hoehe: u32) -> Vec<u8> {
    let jpeg = bild(breite, hoehe, image::ImageFormat::Jpeg);
    let mut exif = b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01".to_vec();
    exif.extend(b"\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0");
    let mut aus = jpeg[..2].to_vec();
    aus.extend([0xFF, 0xE1]);
    aus.extend((exif.len() as u16 + 2).to_be_bytes());
    aus.extend(exif);
    aus.extend(&jpeg[2..]);
    aus
}

#[test]
fn scan_als_grundlage_und_haeuser_darauf() {
    let (_d, mut p, z) = projekt(&["1", "2"]);
    let png = bild(400, 300, image::ImageFormat::Png);
    let imp = p.plan_importieren_bild(&plan("Scan", z), &png).unwrap();
    assert_eq!((imp.flaechen, imp.nummern), (0, 0));
    assert_eq!(imp.nur_im_projekt, ["1", "2"]);
    let a = p.plan_ansicht(imp.plan_id).unwrap().unwrap();
    assert_eq!(a.rahmen, [0.0, 0.0, 400.0, 300.0]);
    assert!(a.bild);
    assert_eq!(p.plan_bild(imp.plan_id).unwrap(), Some(png), "unverändert");

    let id = p.haus_setzen(imp.plan_id, "1", 200.0, 100.0).unwrap();
    let f = flaeche_von(&p, imp.plan_id, id);
    assert_eq!(f.art, FlaechenArt::Punkt);
    // 0,8 % der kürzeren Seite als Radius
    assert!((f.umriss[2] - f.umriss[0] - 4.8).abs() < 0.1, "{f:?}");
}

#[test]
fn gedrehtes_handyfoto_liegt_richtig() {
    let (_d, mut p, z) = projekt(&["1"]);
    let imp = p
        .plan_importieren_bild(&plan("Foto", z), &gedrehtes_foto(400, 300))
        .unwrap();
    let a = p.plan_ansicht(imp.plan_id).unwrap().unwrap();
    assert_eq!(a.rahmen, [0.0, 0.0, 300.0, 400.0]);
}

#[test]
fn was_kein_bild_ist_wird_abgelehnt() {
    let (_d, mut p, z) = projekt(&["1"]);
    let e = p
        .plan_importieren_bild(&plan("Scan", z), b"kein Bild")
        .unwrap_err()
        .to_string();
    assert!(e.contains("PNG") && e.contains("JPG"), "{e}");
    let zu_gross = vec![0; kern::karte::BILD_MAX_BYTES + 1];
    let e = p
        .plan_importieren_bild(&plan("Scan", z), &zu_gross)
        .unwrap_err()
        .to_string();
    assert!(e.contains("30 MB"), "{e}");
    assert!(p.plaene().unwrap().is_empty());
    let png = bild(4, 3, image::ImageFormat::Png);
    assert!(
        p.plan_importieren_bild(&plan(" ", z), &png).is_err(),
        "ohne Namen"
    );
}

#[test]
fn svg_plan_hat_kein_bild() {
    let (_d, p, plan) = testplan();
    assert_eq!(p.plan_bild(plan).unwrap(), None);
    assert!(!p.plan_ansicht(plan).unwrap().unwrap().bild);
}
