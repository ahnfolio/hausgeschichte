#!/usr/bin/env python3
"""Erzeugt das erfundene Dorf Haselbronn: fünf Brandkataster-Abschriften, ein
Bürgerbuch-Verzeichnis und einen Plan.

    python3 beispiel/erzeugen.py

Alle Personen, Häuser und Werte sind ausgedacht. Der Aufbau der Tabellen (Spalten, „nun“, „und“,
Zweitschrift, Umnummerierung 1817, unklare Lesungen) folgt echten Abschriften, damit Programm und
Tests alles zeigen können. Dieselbe Eingabe ergibt dieselben Dateien.
"""

import math
import random
import zipfile
from pathlib import Path
from xml.sax.saxutils import escape

ZIEL = Path(__file__).resolve().parent
W = random.Random(1833)

MAENNER = ["Adam", "Andreas", "Anton", "Caspar", "Christoph", "Franz", "Friedrich", "Georg",
           "Heinrich", "Johann", "Joseph", "Kilian", "Lorenz", "Martin", "Michael", "Peter",
           "Philipp", "Sebastian", "Valentin", "Wilhelm"]
FAMILIEN = ["Ackerbühl", "Birkenstock", "Dornfeld", "Eberwein", "Falkner", "Grasmück", "Hollerbach",
            "Immergrün", "Kestenholz", "Lindacker", "Mohrenweiser", "Nussbickel", "Pfannkuch",
            "Rosengarten", "Silberhorn", "Steinhübel", "Traubinger", "Vogelgsang", "Wiesengrund",
            "Zaunkönig"]
BERUFE = ["Bauer", "Bäcker", "Büttner", "Häcker", "Metzger", "Schneider", "Schuster", "Wagner"]
# Schreibweisen, wie sie in alten Büchern wechseln
VARIANTEN = {"Eberwein": "Ebberwein", "Lindacker": "Lindaker", "Dornfeld": "Dornfeldt",
             "Silberhorn": "Silberhorm", "Pfannkuch": "Pfankuch", "Kilian": "Killian",
             "Michael": "Michel", "Joseph": "Josef", "Peter": "Petter"}
GASSEN = ["in der Lindengasse", "in der Kirchgasse", "am Mühlbach", "in der Obergasse"]

HAELFTEN = [12, 55, 101, 124]  # Häuser wie 12 ½
LETZTES = 160
UMNUMMERIERT_AB = 125  # 1817 rücken die Häuser dahinter um eins auf


def anders(name):
    for a, b in VARIANTEN.items():
        if a in name.split():
            return name.replace(a, b)
    return name


def person():
    return f"{W.choice(MAENNER)} {W.choice(FAMILIEN)}"


def nachfolger(alt):
    """Meist der Sohn, sonst jemand anderes."""
    if W.random() < 0.6:
        return f"{W.choice(MAENNER)} {alt.split()[-1]}"
    return person()


class Haus:
    def __init__(self, alt, neu):
        self.alt, self.neu = alt, neu
        self.b1 = person()
        self.b3 = nachfolger(self.b1) if W.random() < 0.5 else self.b1
        self.b4 = [nachfolger(self.b3)]
        while len(self.b4) < 4 and W.random() < 0.55:
            self.b4.append(nachfolger(self.b4[-1]))
        self.beruf = W.choice(BERUFE) if W.random() < 0.5 else None
        self.wert = W.randrange(2, 9) * 50
        self.scheuer = W.randrange(1, 5) * 50 if W.random() < 0.7 else None
        self.stall = W.randrange(2, 8) * 10 if W.random() < 0.6 else None


def haeuser():
    liste = []
    for i in range(1, LETZTES + 1):
        rueckt = 1 if i >= UMNUMMERIERT_AB else 0
        liste.append(Haus(str(i), str(i + rueckt)))
        if i in HAELFTEN:
            liste.append(Haus(f"{i} ½", "125" if i == 124 else f"{i} ½"))
    return liste


DORF = haeuser()


def gebaeude(h):
    g = [("1 Haus", h.wert)]
    if h.scheuer:
        g.append(("1 Scheuern", h.scheuer))
    if h.stall:
        g.append(("1 Stallung", h.stall))
    return g


def neben(links, rechts):
    """Zwei Spaltenblöcke nebeneinander, der kürzere mit Leerzellen."""
    breite_l = max((len(z) for z in links), default=0)
    breite_r = max((len(z) for z in rechts), default=0)
    n = max(len(links), len(rechts))
    aus = []
    for i in range(n):
        z_l = list(links[i]) if i < len(links) else []
        z_r = list(rechts[i]) if i < len(rechts) else []
        aus.append(z_l + [""] * (breite_l - len(z_l)) + z_r + [""] * (breite_r - len(z_r)))
    return aus


def buch1():
    z = [["Nro.", "", "Besitzer", "Gebäude", "Werth"], ["der Häuser", "", "", "fl."], []]
    fest = {
        "1": [["1", "1-4", "Peter Ackerbühl Müller", "Eine Mahlmühle", "1000"],
              ["", "", "", "mit 2 Gang"], ["", "", "", "1 Scheuern", "200"]],
        "2": [["2", "1-4", "Martin Traubinger", "1 Mühle mit 1 Gang", "500"]],
        "3": [["3", "1-4", "Andreas Mohrenweiser Müller", "1 Mühle mit 1 Gang", "650"],
              ["", "", "", "1 Scheuer", "160"]],
        "10": [["10", "1", "Gemeinde", "1 Haus", "100"], ["", "", "Armenhaus genannt"]],
        "20": [["20", "1-4", "Kilian Zaunkönig Ki.", "1 Haus", "150"]],
        "30": [["30", "1-4", "Adam Steinhübel alt", "1 Haus", "250"]],
        "40": [["40", "1-4", "Philipp Rosengarten", "1 Haus", "300"], ["", "", "abg. 1805"]],
        "102": [["102", "1-4", "Georg Falkner", "1 Haus", "400"],
                ["", "", "", "1 Scheuer", "150"],
                ["", "", "", "1 große Stallung", "70"],
                ["", "", "", "1 kleine Stallung", "30"]],
        "108": [["108", "1", "Barthel Hollerbach", "1 Haus"]],
        "124 ½": [["124 ½", "1,2,5", "Gemeinde", "Ein Rathhaus samt", "700"], ["", "", "", "Schul"],
                  ["", "", "", "1 Scheuern", "100"], ["", "", "", "1 Stallung", "50"]],
    }
    for h in DORF:
        if h.alt in fest:
            z += fest[h.alt]
        else:
            links = [[h.alt, "1-4", h.b1]]
            if int(h.alt.split()[0]) % 23 == 0:
                links += [["", "", "nun"], ["", "", h.b3]]
            z += neben(links, [[a, str(w)] for a, w in gebaeude(h)])
        z.append([])
    z += [["Abgeschlossen und unterschrieben."], [], ["Beigelegte Urkunden:"], [],
          ["1. Philipp Grasmück", "", "", "Hausnr. 51 u. 52", "20.07.1770"],
          ["2. Peter Nussbickel W.", "", "", "89 u. 90", "02.01.1781"],
          ["3. Jakob Falkner", "", "", "101 u. 102", "09.01.1783"]]
    return z


def buch2():
    """Zweitschrift von Buch 1: gleiche Personen, oft anders geschrieben, manches fehlt („x“)."""
    z = [["Nro.", "Besitzer", "Gebäude", "Werth"], ["der Häuser", "", "", "fl."], []]
    fest = {
        "1": [["1", "x"]],
        "2": [["2", "Martin Traubinger", "Eine Mühle", "500"]],
        "3": [["3", "Andreas Mohrenweiser Müller", "Eine Mühle", "650"], ["", "", "Eine Scheuer", "160"]],
        "10": [["10", "Gemeinde", "Eine Behausung", "100"], ["", "Armenhaus genannt"]],
        "20": [["20", "x"]],
        "30": [["30", "Adam Steinhübel alt", "Ein Haus", "250"]],
        "40": [["40", "Philipp Rosengarten", "Ein Haus", "300"]],
        "102": [["102", "Georg Falkner", "Ein Haus", "400"],
                ["", "", "Scheuer", "150"],
                ["", "", "große Stallung", "70"],
                ["", "", "kleine Stallung", "30"]],
        "108": [["108", "x"]],
        "124 ½": [["124 ½", "Gemeinde", "Ein Rathhaus samt", "700"], ["", "", "Schul"],
                  ["", "", "Eine Scheuern", "100"]],
    }
    for h in DORF:
        if h.alt in fest:
            z += fest[h.alt]
        elif int(h.alt.split()[0]) % 9 == 0:
            z.append([h.alt, "x"])
        else:
            name = anders(h.b1) if W.random() < 0.35 else h.b1
            z += neben([[h.alt, name]], [[a.replace("1 ", "Ein "), str(w)] for a, w in gebaeude(h)])
        z.append([])
    return z


def buch3():
    z = [["Nro.", "Namen des", "Einschreibung", "Benennung des", "Anschlag"],
         ["des", "Besitzers", "des Tags- und Jahrs", "Hauses oder des", "fl. fränk."],
         ["Hauses", "", "", "Gebäudes"], []]
    fest = {
        "1": [["1", "Peter Ackerbühl", "", "1 Mühle", "1000"], ["", "", "", "1 Scheuern", "200"]],
        "2": [["2", "Martin Traubinger", "", "1 Mühle", "500"]],
        "3": [["3", "Andreas Mohrenweiser Müller", "", "1 Mühle", "650"]],
        "30": [["30", "Adam Steinhübel jung", "4. März 1809", "1 Haus", "250"]],
        "102": [["102", "Niclaus Falkners W.", "29. Juli 1808", "1 Haus", "400"],
                ["", "", "", "1 Scheuer", "150"],
                ["", "", "", "1 große Stallung", "70"],
                ["", "", "", "1 kleine Stallung", "30"]],
        "108": [["108", "", "", "1 Haus"]],
        "124 ½": [["124 ½", "Gemeinde", "", "1 Schul- und Rathhaus", "700"], ["", "", "", "1 Scheuern", "150"],
                  ["", "", "", "1 Stallung", "50"]],
    }
    for h in DORF:
        if h.alt in fest:
            z += fest[h.alt]
        else:
            datum = ""
            if h.b3 != h.b1:
                datum = f"{W.randrange(1, 28)}. {W.choice(['Mai', 'Juni', 'September'])} {W.randrange(1806, 1816)}"
            z += neben([[h.alt, h.b3, datum]], [[a, str(w)] for a, w in gebaeude(h)])
        z.append([])
    z += [["Abgeschlossen und unterschrieben."], [], ["Beigelegte Atteste:"], [],
          ["1. Joseph Birkenstock", "", "", "34", "23.02.1807"]]
    return z


def buch4():
    z = [["Haus", "fortl.", "Namen", "Brandassekuranz", "Datum des"],
         ["Nr.", "Nr.", "", "Aufschlag", "Beitrittes oder"], ["", "", "", "fl.", "Austrittes"], []]
    fest = {
        "1": [["1", "{}", "Peter Ackerbühl"], ["", "", "Müller"], ["", "", "nun"],
              ["", "", "Katharina Ackerbühl"], [],
              ["", "", "Wohnhaus", "1000", "5. November 1828"], ["", "", "", "700", "13. August 1840"],
              ["", "", "Scheuer", "600/1400", "„"], ["", "", "Stallung", "280", "„"],
              ["", "", "die Haselmühle genannt"]],
        "3": [["3", "{}", "Friedrich Mohrenweiser"], [],
              ["", "", "a. Wohnhaus und", "1250", "2. Juni 1830"],
              ["", "", "Mühle", "3170", "3. Mai 1860", "pro 1859/60"],
              ["", "", "b. Scheuer", "250", "2. Juni 1830"],
              ["", "", "Steinmühle"], ["", "", "genannt"], ["", "", "nun"],
              ["", "", "Mohrenweiser Andreas Müller"]],
        "10": [["10", "{}", "die Gemeinde"], [], ["", "", "Armenhaus", "100", "1. Oktober 1817"]],
        "102": [["102", "{}", "Martin Falkner"], ["", "", "Marktschiffer"], [],
                ["", "", "Gasthaus", "550", "22. September 1831"], ["", "", "Scheuer", "250", "„"],
                ["", "", "Stallung", "100", "„"], ["", "", "Nebenbau", "150", "„"],
                ["", "", "in der Lindengasse"], [], ["", "", "nun"], ["", "", "Wilhelm Vogelgsang"],
                ["", "", "nun"], ["", "", "Joseph Rosengarten"], ["", "", "nun"],
                ["", "", "Johann Grasmück"]],
        "108": [["108", "{}", "Joseph Hollerbach"], ["", "", "Bauer"], ["", "", "und"],
                ["", "", "Joseph Pfannkuch"], ["", "", "Bauer"], [],
                ["", "", "Wohnhaus", "200", "1. Oktober 1817"], ["", "", "Nebengebäude", "200", "„"],
                ["", "", "Scheuer", "110", "„"], [], ["", "", "nun"], ["", "", "Adam Silberhorn"],
                ["", "", "und"], ["", "", "Johann Eberwein"], [], ["", "", "Anton Dornfeld"]],
        "125": [["125", "{}", "die Gemeinde"], ["", "", "Haselbronn"], [],
                ["", "", "Rathhaus", "700", "1. Oktober 1817"], ["", "", "Holz und Heubau", "150", "1. Oktober 1817"],
                ["", "", "", "200", "11. Januar 1861", "pro 1860/61"], ["", "", "Stallung", "50", "1. Oktober 1817"],
                ["", "", "", "100", "11. Januar 1861"]],
    }
    kurz = {
        "20": "Kilian Zaunkönig Ki.", "50": "Lindacker Georg", "60": "Eberwein Michael",
        "70": "Traubinger Franz", "80": "Vogelgsang Peter", "90": "Zaunkönig Adam",
    }
    # Zeilen, die das Programm nicht zuordnen kann und dem Nutzer vorlegt
    raetsel = {n: "Haselbronn" for n in range(5, 125, 13)}
    raetsel |= {n: "vormals herrschaftlich" for n in range(9, 160, 31)}
    fortl = 0
    for h in DORF:
        if h.neu == "2":
            continue
        fortl += 1
        if h.neu in fest:
            z += [[t.replace("{}", str(fortl)) for t in zeile] for zeile in fest[h.neu]] + [[]]
            continue
        z.append([h.neu, str(fortl), kurz.get(h.neu, h.b4[0])])
        if h.beruf and h.neu not in kurz:
            z.append(["", "", h.beruf])
        nr = int(h.neu.split()[0])
        if "½" not in h.neu and nr in raetsel:
            z.append(["", "", raetsel[nr]])
        z.append([])
        datum = f"1. Oktober {1817 if nr % 4 else 1829}"
        z.append(["", "", "Wohnhaus", str(h.wert + 50), datum])
        if nr % 5 == 0:
            z.append(["", "", "", str(h.wert + 200), f"{W.randrange(1, 28)}. Mai {W.randrange(1840, 1866)}"])
        if h.scheuer:
            z.append(["", "", "Scheuer", str(h.scheuer), "„" if nr % 5 else datum])
        if h.stall:
            z.append(["", "", "Stallung", str(h.stall + 10), datum])
        if nr % 7 == 0:
            z.append(["", "", W.choice(GASSEN)])
        for n in h.b4[1:]:
            z += [["", "", "nun"], ["", "", n]]
        z.append([])
    return z


def buch5():
    z = [["Folio", "Haus-", "Gebäude", "Assecura-", "Eigentümer", "Eintritt", "Austritt", "Besondere"],
         ["", "Nummer", "Benennung der", "tions-", "", "", "", "Bemerkung"],
         ["", "", "Haupt- und Nebengebäude", "anschlag"], ["", "", "", "fl."], []]
    fest = {
        "1": [["{}", "1", "a. Wohnhaus mit Mühle", "", "Peter Ackerbühl", "16. Oktober 1828"],
              ["", "", "b. Scheuer"], ["", "", "c. Stallung", "ges. 1600"]],
        "3": [["{}", "3", "a. Wohnhaus mit Mühle", "1250", "Friedrich Mohrenweiser W.", "übertragen", "Ok. 1823"],
              ["", "", "b. Scheuer", "250", "nc."], ["", "", "", "", "Andreas Mohrenweiser"]],
        "102": [["{}", "102", "a. Wohnhaus", "400 550", "Martin Falkner Marktfahrer", "übertragen",
                 "14. September 1825", "Mertin Falkner"],
                ["", "", "b. Scheuer", "200 250", "", "21. September 1831"],
                ["", "", "c. Stallung", "70 150"], ["", "", "d. kleine Stallung", "30 100"]],
        "108": [["{}", "108", "a. Wohnhaus", "400", "Klaus Hollerbachs Töchter", "übertragen"],
                ["", "", "b. Wohnhaus klein neu", "200", "Joseph Pfannkuch", "", "11. Januar 1836"],
                ["", "", "c. Scheuer", "110", "Johann Eberwein"]],
        "125": [["{}", "125", "a. Schul- und Rathhaus", "700", "Gemeinde", "übertragen"],
                ["", "", "b. Holz- und Heubau", "150"], ["", "", "c. Stallung", "50"]],
    }
    for i, h in enumerate(DORF):
        if h.neu == "2":
            continue
        folio = str(i // 2 + 1) if i % 2 == 0 else ""
        nr = int(h.neu.split()[0])
        if h.neu in fest:
            z += [[t.replace("{}", folio) for t in zeile] for zeile in fest[h.neu]] + [[]]
            continue
        g = [["a. Wohnhaus", str(h.wert + 50) if nr % 11 else f"{h.wert} {h.wert + 50}"]]
        if h.scheuer:
            g.append(["b. Scheuer", str(h.scheuer)])
        name = anders(h.b4[0]) if W.random() < 0.4 else h.b4[0]
        besitzer = [[name, "übertragen", f"{W.randrange(1, 28)}. Juni {W.randrange(1822, 1839)}" if len(h.b4) > 1 else ""]]
        if len(h.b4) > 1:
            besitzer.append([h.b4[1]])
        if nr % 29 == 0:
            besitzer[0][0] = f"{h.b4[0]}s Töchter"
        zeilen = neben(g, besitzer)
        z += [[folio if j == 0 else "", h.neu if j == 0 else ""] + q for j, q in enumerate(zeilen)] + [[]]
    return z


def buergerbuch():
    """Verzeichnis zu einem Bürgerbuch: eine Zeile je Person, für den Import einer Tabelle."""
    z = [["Alphabetisches Verzeichnis zum Bürgerbuch"], [], ["Zeitraum: 1875 – 1885"], [],
         ["Hs.Nr./", "Name:", "Beruf:", "Seite:", "Anmerkung:"], ["Besitznr.:"], []]
    buchstabe, seite = "", 0
    personen = sorted({(f"{h.b4[-1].split()[-1]} {W.choice(MAENNER)}", h.neu) for h in DORF[::3]})
    for name, nr in personen:
        if name[0] != buchstabe:
            buchstabe = name[0]
            z += [[], ["", buchstabe]]
        seite += W.randrange(1, 4)
        z.append([nr if seite % 13 else "o. Hs.-Nr.", name, W.choice(BERUFE), str(seite), "†" if seite % 5 == 0 else ""])
    return z


def ods(pfad, zeilen):
    def zelle(t):
        return (f'<table:table-cell office:value-type="string"><text:p>{escape(t)}</text:p></table:table-cell>'
                if t else "<table:table-cell/>")

    koerper = "\n".join(
        "<table:table-row>" + ("".join(zelle(t) for t in z) or "<table:table-cell/>") + "</table:table-row>"
        for z in zeilen)
    raum = "urn:oasis:names:tc:opendocument:xmlns"
    kopf = (f'<?xml version="1.0" encoding="UTF-8"?>\n<office:document-content xmlns:office="{raum}:office:1.0" '
            f'xmlns:table="{raum}:table:1.0" xmlns:text="{raum}:text:1.0" office:version="1.3">'
            '<office:body><office:spreadsheet><table:table table:name="Haselbronn">\n')
    inhalt = f"{kopf}{koerper}\n</table:table></office:spreadsheet></office:body></office:document-content>\n"
    typ = "application/vnd.oasis.opendocument.spreadsheet"
    liste = (f'<?xml version="1.0" encoding="UTF-8"?>\n<manifest:manifest xmlns:manifest="{raum}:manifest:1.0" '
             f'manifest:version="1.3"><manifest:file-entry manifest:full-path="/" manifest:media-type="{typ}"/>'
             '<manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>\n')
    with zipfile.ZipFile(pfad, "w") as d:
        for name, text, art in [("mimetype", typ, zipfile.ZIP_STORED), ("content.xml", inhalt, zipfile.ZIP_DEFLATED),
                                ("META-INF/manifest.xml", liste, zipfile.ZIP_DEFLATED)]:
            # festes Datum: gleiche Eingabe, gleiche Datei
            d.writestr(zipfile.ZipInfo(name, (1980, 1, 1, 0, 0, 0)), text, art)


def plan():
    """Hausnummernplan von 1833: vier Gassen mit Häusern auf beiden Seiten, Kirche, Bach."""
    aus = ['<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" '
           'viewBox="0 0 1600 1100">',
           '<g inkscape:groupmode="layer" inkscape:label="Gewässer">',
           '<path d="M 0 1010 C 400 960 700 1070 1000 1020 S 1500 980 1600 1030 L 1600 1070 C 1300 1030 1100 1080 '
           '900 1070 S 300 1010 0 1060 Z" fill="#5599ff"/>', "</g>",
           '<g inkscape:groupmode="layer" inkscape:label="Häuser" stroke="#333333" stroke-width="1">']
    schrift = []

    def haus(nr, x, y, b, t, farbe="#ff5555"):
        ecken = [(x, y), (x + b, y + W.uniform(-3, 3)), (x + b + W.uniform(-3, 3), y + t), (x + W.uniform(-3, 3), y + t)]
        aus.append('<path d="M ' + " L ".join(f"{a:.1f} {c:.1f}" for a, c in ecken) + f' Z" fill="{farbe}"/>')
        schrift.append(f'<text x="{x + b / 2 - 3.2 * len(nr):.1f}" y="{y + t / 2 + 4:.1f}" font-size="12">{nr}</text>')

    # 101 ½ und das letzte Haus fehlen im Plan, 170 bis 172 stehen nur dort, „108 a-b“ ist unklar
    fehlt = ("1", "2", "3", "101 ½", str(LETZTES + 1))
    nummern = [h.neu for h in DORF if h.neu not in fehlt] + ["170", "171", "172", "108 a-b"]
    je = math.ceil(len(nummern) / 8)
    for i, nr in enumerate(nummern):
        reihe, platz = divmod(i, je)
        gasse, unten = divmod(reihe, 2)
        y0 = 110 + gasse * 215 + 14 * math.sin(platz / 3)
        x = 60 + platz * (1420 / je) + W.uniform(-3, 3)
        haus(nr, x, y0 + (105 if unten else 0), 1420 / je - 14 + W.uniform(-6, 3), 46 + W.uniform(-6, 6))
    for nr, x in [("1", 250), ("3", 1180)]:
        haus(nr, x, 950, 70, 50)
    aus.append('<path d="M 1500 420 L 1570 420 L 1570 540 L 1500 540 Z" fill="#aa4444"/>')
    schrift.append('<text x="1516" y="484" font-size="13">Kirche</text>')
    for i, name in enumerate(["Obergasse", "Kirchgasse", "Lindengasse", "Untergasse"]):
        schrift.append(f'<text x="700" y="{190 + i * 215}" font-size="17">{name}</text>')
    schrift.append('<text x="640" y="1052" font-size="17">Haselbach</text>')
    return "\n".join(aus + ["</g>", '<g inkscape:groupmode="layer" inkscape:label="Beschriftung">'] + schrift + ["</g>", "</svg>", ""])


def main():
    for nr, jahre, buch in [(1, "1796 bis 1805", buch1), (2, "1796 bis 1804", buch2), (3, "1805 bis 1817", buch3),
                            (4, "1817 bis 1871", buch4), (5, "1821 bis 1840", buch5)]:
        ods(ZIEL / f"Brandkataster BVII {nr} {jahre}.ods", buch())
    ods(ZIEL / "Bürgerbuch Verzeichnis 1875 bis 1885.ods", buergerbuch())
    (ZIEL / "Hausnummernplan 1833.svg").write_text(plan(), encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
