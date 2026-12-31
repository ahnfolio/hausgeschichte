#!/usr/bin/env python3
"""Erfundene Quellenseiten aus Haselbronn: Bilder, Abschriften und Angaben zu jeder Seite.

    python3 beispiel/quellen/erzeugen.py [Lesepult-Ordner]

Schreibt neben dieses Skript je Seite ein Bild und eine Textdatei, dazu `seiten.json`. Mit einem
Ordner entsteht dort außerdem alles im Format des Lesepults (nur zum Prüfen der Übergabe).
Alle Personen, Häuser und Texte sind ausgedacht; die Häuser passen zu den Brandkatastern in `beispiel/`.
Braucht Pillow, fonttools und brotli. Die Schriften lädt das Skript einmal von registry.npmjs.org
in den Zwischenspeicher; sie liegen nicht im Repository (siehe LIZENZ.md).
"""
import hashlib, io, json, random, re, sys, tarfile, tempfile, urllib.request
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont, ImageFilter
HIER=Path(__file__).resolve().parent
LESEPULT=Path(sys.argv[1]) if len(sys.argv)>1 else None
R=random.Random(1824)
FASSUNG='6.0.0'   # der npm-Pakete @fontsource/<Schrift>
BR,HO=2000,2800

def schrift_datei(name):
    ziel=Path(tempfile.gettempdir())/'haselbronn-schriften'/f'{name}.ttf'
    if not ziel.exists():
        from fontTools.ttLib import TTFont
        url=f'https://registry.npmjs.org/@fontsource/{name}/-/{name}-{FASSUNG}.tgz'
        paket=tarfile.open(fileobj=io.BytesIO(urllib.request.urlopen(url).read()))
        f=TTFont(io.BytesIO(paket.extractfile(f'package/files/{name}-latin-400-normal.woff2').read()))
        f.flavor=None; ziel.parent.mkdir(exist_ok=True); f.save(ziel)
    return str(ziel)

def papier(b,h,doppelt=False):
    def rausch(w,hh,streu,mitte):
        k=Image.frombytes('L',(w,hh),bytes(max(0,min(255,int(R.gauss(mitte,streu)))) for _ in range(w*hh)))
        return k.resize((b,h),Image.BICUBIC)
    fein=Image.effect_noise((b//2,h//2),14).resize((b,h))
    grob=rausch(9,13,26,128); mittel=rausch(60,84,16,128)
    n=Image.blend(Image.blend(grob,mittel,.4),fein,.25)
    blatt=Image.merge('RGB',[n.point([int(m+(i-128)*s) for i in range(256)]) for m,s in((231,.16),(216,.20),(183,.26))])
    d=ImageDraw.Draw(blatt)
    # Tischkante und dunkler Blattrand, bei Doppelseiten der Falz
    dunkel=Image.new('L',(b//4,h//4),255); e=ImageDraw.Draw(dunkel)
    e.rectangle([0,0,b//4-1,h//4-1],outline=120,width=10)
    if doppelt:
        e.line([(b//8,0),(b//8,h//4)],fill=150,width=54); e.line([(b//8,0),(b//8,h//4)],fill=30,width=12)
    dunkel=dunkel.filter(ImageFilter.GaussianBlur(9)).resize((b,h),Image.BICUBIC)
    blatt=Image.composite(blatt,Image.new('RGB',(b,h),(96,74,50)),dunkel)
    rand=Image.new('RGB',(b,h),(58,47,38)); m=Image.new('L',(b,h),0)
    ImageDraw.Draw(m).polygon([(26,22),(b-30,28),(b-24,h-26),(22,h-32)],fill=255)
    rand.paste(blatt,(0,0),m); return rand

class Blatt:
    def __init__(s,schrift,gr,dick=0,b=BR,h=HO,doppelt=False):
        s.b,s.h,s.gr,s.dick,s.doppelt=b,h,gr,dick,doppelt
        s.pf=schrift_datei(schrift); s.bild=papier(b,h,doppelt)
        s.tinte=Image.new('L',(b,h),0); s.d=ImageDraw.Draw(s.tinte); s.zeilen=[]
    def wort(s,x,y,t,gr):
        f=ImageFont.truetype(s.pf,gr); s.d.text((x,y),t,font=f,fill=R.randint(205,250),anchor='ls',stroke_width=s.dick)
        return f.getlength(t)
    def schreibe(s,x,y,t,gr=None):
        """Grundlinie y; Wörter schwanken leicht."""
        gr=gr or s.gr; f=ImageFont.truetype(s.pf,gr); x0=x
        for w in t.split(' '):
            x+=s.wort(x,y+R.uniform(-2.5,2.5),w,gr)+f.getlength(' ')*R.uniform(1.0,1.25)
        return x0,x-f.getlength(' ')
    def zeile(s,y,teile,gr=None,text=None,**mehr):
        """teile: [(x, sichtbarer Text)]"""
        lagen=[s.schreibe(x,y,klar(t),gr) for x,t in teile]
        g=gr or s.gr; stellen=[]
        for x,t in teile:   # [?Wort]: schreiben, dann verwischen
            for m in re.finditer(r'\[\?([^\]]*)\]',t if text is None else ''):
                f=ImageFont.truetype(s.pf,g); a=x+f.getlength(klar(t[:m.start()]))*1.03; l=f.getlength(m[1])
                s.verwischen(a+l*.6,y); stellen.append(lesart(m[0],round(a/s.b,3),[m[1]],'verwischt'))
        z={'n':len(s.zeilen)+1,'y':round((y-g*.16)/s.h,4),'x0':round(lagen[0][0]/s.b,4),'x1':round(lagen[-1][1]/s.b,4),
           'text':text if text is not None else '\t'.join(t for _,t in teile)}
        if len(teile)>1: z['spalten']=[round(l[0]/s.b,4) for l in lagen]
        if stellen: z['unsicher']=stellen
        z.update(mehr); s.zeilen.append(z); return z
    def verwischen(s,cx,y):
        for _ in range(7):
            r=R.uniform(7,13); px,py=cx+R.gauss(0,10),y-14+R.gauss(0,8)
            s.d.ellipse([px-r,py-r*.8,px+r,py+r*.8],fill=205)
    def speichern(s,pfad):
        pfad.parent.mkdir(parents=True,exist_ok=True)
        aus=Image.composite(Image.new('RGB',s.bild.size,(52,36,24)),s.bild,s.tinte.filter(ImageFilter.GaussianBlur(.7)))
        aus.thumbnail((2000,2000),Image.LANCZOS); aus.save(pfad,quality=86)

def klar(t): return re.sub(r'\[\?([^\]]*)\]',r'\1',t)
def eid(t): return 'e-'+hashlib.md5(t.encode()).hexdigest()[:8]
def lesart(stelle,x,lesarten,grund): return {'stelle':stelle,'x':x,'lesarten':lesarten,'zeichen':None,'grund':grund}
def P(rolle,vor=None,name=None,beruf=None,**k):
    d={'rolle':rolle}
    if k.get('bez'): d['bezeichnung']=k['bez']
    for a,b in(('vorname',vor),('name',name),('beruf',beruf),('stand',k.get('stand')),('herkunft',k.get('herkunft'))):
        if b: d[a]=b
    return d

def registerseite(kopf,jahr,eintraege,art,schrift,gr,dick,rel,hsnr=True):
    """eintraege: (Datum iso, Tagtext, [Zeilen], Hausnummer, Personen, Extras)"""
    b=Blatt(schrift,gr,dick)
    b.zeile(230,[(620,kopf)],int(gr*1.25))
    b.zeile(330,[(860,jahr)],int(gr*1.15),text=jahr)
    b.zeile(440,[(130,'Tag'),(520,'Namen'),(1700,'Hs. Nr.')],int(gr*.85))
    y=565; liste=[]
    for iso,tag,texte,haus,personen,x in eintraege:
        nummern=[]
        for i,t in enumerate(texte):
            teile=[(120,tag)] if i==0 else []
            teile.append((430,t))
            if i==0 and haus: teile.append((1735,haus))
            sicht=[(a,re.sub(r'\[\?([^\]]*)\]',lambda m:m[1] or x.get('klecks','Rebst'),q)) for a,q in teile]
            voll='\t'.join(q for _,q in teile)
            if i: voll='\t'+voll
            z=b.zeile(y,sicht,text=voll)
            if i: z['spalten']=[round(120/BR,4)]+[z['x0']] if len(sicht)==1 else z['spalten']
            stellen=re.findall(r'\[\?[^\]]*\]',voll)
            if stellen:
                z['unsicher']=[lesart(s,round(x['stelle_x'][s],3),*x['lesarten'][s]) for s in stellen]
                for s in stellen:
                    cx=x['stelle_x'][s]*BR
                    if s!='[?]':   # verwischt
                        cx+=52 if s=='[?28]' else 150
                        b.verwischen(cx,y)
                    else:   # Tintenfleck über dem Wort
                        cx+=35
                        for _ in range(26):
                            r=R.uniform(6,24); px,py=cx+R.gauss(75,42),y-18+R.gauss(0,12)
                            b.d.ellipse([px-r,py-r*.7,px+r,py+r*.7],fill=235)
            nummern.append(z['n']); y+=int(gr*1.62)
        liste.append({'nr':len(liste)+1,'id':eid(rel+iso+tag+texte[0]),'art':art,'zeilen':nummern,'datum':iso,
            'hausnummer':haus,'personen':personen,'alter':x.get('alter'),'ursache':x.get('ursache'),'bemerkung':None})
        y+=int(gr*.62)
    assert y<HO-60,(rel,y)
    return b,liste

T='Täufling'; V='Vater'; M='Mutter'
taufen1=[
 ('1824-01-04','4. Jan.',['Anna Marg., T. d. Joh. Ackerbühl, Häck.,','u. d. Kath. geb. Falkner'],'24',
   [P(T,'Anna Marg.'),P(V,'Joh.','Ackerbühl','Häck.'),P(M,'Kath.','Falkner')],{}),
 ('1824-02-11','11. Febr.',['Philipp, S. d. Casp. Grasmück, Schnd.,','u. d. Barb. geb. Wiesengrund'],'85',
   [P(T,'Philipp'),P(V,'Casp.','Grasmück','Schnd.'),P(M,'Barb.','Wiesengrund')],{}),
 ('1824-03-22','22. März',['Joseph, S. d. Seb. Immergrün, Schust.,','u. d. Wlb. geb. Dornfeld'],'67',
   [P(T,'Joseph'),P(V,'Seb.','Immergrün','Schust.'),P(M,'Wlb.','Dornfeld')],{}),
 ('1824-05-02','2. Mai',['Eva Kath., T. d. Chr. Immergrün, Häck.,','u. d. Chr. geb. Pfannkuch'],'135',
   [P(T,'Eva Kath.'),P(V,'Chr.','Immergrün','Häck.'),P(M,'Chr.','Pfannkuch')],{}),
 ('1824-07-30','30. Juli',['Peter, S. d. Mart. Falkner, Mktsch.,','u. d. Elis. geb. Vogelgsang'],'102',
   [P(T,'Peter'),P(V,'Mart.','Falkner','Mktsch.'),P(M,'Elis.','Vogelgsang')],{}),
 ('1824-09-12','12. Sept.',['Adam, S. d. Pet. Hollerbach, Bckr.,','u. d. Magd. geb. Eberwein'],'13',
   [P(T,'Adam'),P(V,'Pet.','Hollerbach','Bckr.'),P(M,'Magd.','Eberwein')],{}),
 ('1824-10-03','3. Okt.',['Magd., T. d. Heinr. Birkenstock, dto.,','u. d. Ros. geb. Nussbickel'],'[?28]',
   [P(T,'Magd.'),P(V,'Heinr.','Birkenstock','dto.'),P(M,'Ros.','Nussbickel')],
   {'stelle_x':{'[?28]':.8675},'lesarten':{'[?28]':(['28','23'],'letzte Ziffer verwischt')}}),
]
taufen2=[
 ('1825-01-16','16. Jan.',['Barb., T. d. Andr. Steinhübel, Bttn.,','u. d. Ther. geb. Rosengarten'],'43',
   [P(T,'Barb.'),P(V,'Andr.','Steinhübel','Bttn.'),P(M,'Ther.','Rosengarten')],{}),
 ('1825-03-08','8. März',['Mich., S. d. Casp. Wiesengrund, Mezg.,','u. d. Apol. geb. Kestenholz'],'31',
   [P(T,'Mich.'),P(V,'Casp.','Wiesengrund','Mezg.'),P(M,'Apol.','Kestenholz')],{}),
 ('1825-04-19','19. April',['Georg, S. d. Joh. Ackerbühl, Häck.,','u. d. Kath. geb. Falkner'],None,
   [P(T,'Georg'),P(V,'Joh.','Ackerbühl','Häck.'),P(M,'Kath.','Falkner')],{}),
 ('1825-08-09','9. Aug.',['Val., S. d. Frd. Immergrün, Wagn.,','u. d. Marg. geb. [?Lindacker]'],'128',
   [P(T,'Val.'),P(V,'Frd.','Immergrün','Wagn.'),P(M,'Marg.','[?Lindacker]')],
   {'stelle_x':{'[?Lindacker]':.38},'lesarten':{'[?Lindacker]':(['Lindacker','Lindaker','Lindauer'],'Wortmitte unklar')}}),
 ('1825-11-24','24. Nov.',['Anna, T. d. Jos. Hollerbach, Bauer,','u. d. Dor. geb. Silberhorn'],'108',
   [P(T,'Anna'),P(V,'Jos.','Hollerbach','Bauer'),P(M,'Dor.','Silberhorn')],{}),
 ('1826-02-02','2. Febr.',['Georg, S. d. Seb. Immergrün, Schust.,','u. d. Wlb. geb. Dornfeld'],'67',
   [P(T,'Georg'),P(V,'Seb.','Immergrün','Schust.'),P(M,'Wlb.','Dornfeld')],{}),
 ('1826-06-14','14. Juni',['Kil., S. d. Mart. Falkner, Mktsch.,','u. d. Elis. geb. Vogelgsang'],'102',
   [P(T,'Kil.'),P(V,'Mart.','Falkner','Mktsch.'),P(M,'Elis.','Vogelgsang')],{}),
]
S='verstorben'
sterbe=[
 ('1825-02-10','10. Febr.',['Peter, Kind d. Mart. Falkner, Mktsch.,','alt 6 Mon., Gichter'],'102',
   [P(S,'Peter',bez='Kind'),P(V,'Mart.','Falkner','Mktsch.')],{'alter':'6 Mon.','ursache':'Gichter'}),
 ('1825-05-28','28. Mai',['Joh. Ackerbühl d. alt, Häck.,','71 J., Wassersucht'],'24',
   [P(S,'Joh.','Ackerbühl','Häck.',stand='alt')],{'alter':'71 J.','ursache':'Wassersucht'}),
 ('1825-09-03','3. Sept.',['Barb. Grasmück, Ehefrau d. Casp. Grasmück,','Schnd., 38 J., Kindbett'],'85',
   [P(S,'Barb.','Grasmück'),P('Ehemann','Casp.','Grasmück','Schnd.')],{'alter':'38 J.','ursache':'Kindbett'}),
 ('1825-12-19','19. Dez.',['Matth. Kestenholz, ledig, [?],','52 J., Auszehrung'],'66',
   [P(S,'Matth.','Kestenholz','[?]',stand='ledig')],
   {'alter':'52 J.','ursache':'Auszehrung','klecks':'Mezger','stelle_x':{'[?]':.56},'lesarten':{'[?]':([],'Tintenfleck')}}),
 ('1826-01-27','27. Jan.',['Jos. Hollerbach, Bauer, 54 J., Schlagfluß,','hinterl. Witwe Dor.'],'108',
   [P(S,'Jos.','Hollerbach','Bauer'),P('Witwe','Dor.')],{'alter':'54 J.','ursache':'Schlagfluß'}),
 ('1826-03-11','11. März',['Georg, Kind d. Seb. Immergrün, Schust.,','5 Wochen, Husten'],'67',
   [P(S,'Georg',bez='Kind'),P(V,'Seb.','Immergrün','Schust.')],{'alter':'5 Wochen','ursache':'Husten'}),
 ('1826-08-05','5. Aug.',['Marg. Grasmück, Hebamme, Witwe,','70 J., Altersschwäche'],None,
   [P(S,'Marg.','Grasmück','Hebamme',stand='Witwe')],{'alter':'70 J.','ursache':'Altersschwäche'}),
]
# x der unsicheren Stelle wird aus der gezeichneten Zeile gemessen
def messen(schrift,gr,e):
    f=ImageFont.truetype(schrift_datei(schrift),gr)
    for *_,x in e: 
        for s in x.get('stelle_x',{}):
            for t in [q for z in e for q in z[2] if z[-1] is x]:
                if s in t:
                    vor=re.sub(r'\[\?([^\]]*)\]',r'\1',t.split(s)[0]); x['stelle_x'][s]=(430+f.getlength(vor)*1.03)/BR

def trauungen():
    b=Blatt('dawning-of-a-new-day',66,1); liste=[]
    b.zeile(230,[(640,'Trauungen in Haselbronn')],80); b.zeile(330,[(900,'1827')],74)
    B,BT,VB,VT,Z='Bräutigam','Braut','Vater des Bräutigams','Vater der Braut','Zeuge'
    y=480
    for iso,tag,zz,nr,pp in [
        ('1827-01-16','16. Jan.',['Joh. Gg. Falkner, Metzg., led. S. d. Mart. Falkner,','mit Anna Marg. Hollerbach, T. d. Bckr. Pet. Hollerbach','Zeug.: Casp. Grasmück, Andr. Steinhübel'],'102',
         [P(B,'Joh. Gg.','Falkner','Metzg.',stand='led.'),P(VB,'Mart.','Falkner'),P(BT,'Anna Marg.','Hollerbach'),P(VT,'Pet.','Hollerbach','Bckr.'),P(Z,'Casp.','Grasmück'),P(Z,'Andr.','Steinhübel')]),
        ('1827-02-20','20. Febr.',['Casp. Grasmück, Schnd., Wittwer,','mit Barb. Rosengarten, led. T. d. Val. Rosengarten, Bttn.','Zeug.: Mart. Falkner, Seb. Immergrün'],'85',
         [P(B,'Casp.','Grasmück','Schnd.',stand='Wittwer'),P(BT,'Barb.','Rosengarten',stand='led.'),P(VT,'Val.','Rosengarten','Bttn.'),P(Z,'Mart.','Falkner'),P(Z,'Seb.','Immergrün')]),
        ('1827-05-08','8. Mai',['Nic. Birkenstock, Bauer, led. S. d. Phil. Birkenstock,','mit [?Kunig.] Lindacker, v. Mühlheim','Zeug.: Joh. Ackerbühl, Frz. Dornfeld'],'14',
         [P(B,'Nic.','Birkenstock','Bauer',stand='led.'),P(VB,'Phil.','Birkenstock'),P(BT,'[?Kunig.]','Lindacker',herkunft='Mühlheim'),P(Z,'Joh.','Ackerbühl'),P(Z,'Frz.','Dornfeld')]),
        ('1827-06-12','12. Juni',['Matth. Mohrenweiser, Wagn., led. S. d. Jos. Mohrenw.,','mit Dor. Hollerbach, Wwe. d. Jos. Hollerbach sel.','Zeug.: dieselben'],'108',
         [P(B,'Matth.','Mohrenweiser','Wagn.',stand='led.'),P(VB,'Jos.','Mohrenw.'),P(BT,'Dor.','Hollerbach',stand='Wwe.')]),
        ('1827-09-25','25. Sept.',['Heinr. Pfannkuch, Schust., led. S. d. Andr. Pfannkuch,','mit Ther. Eberwein, T. d. Frz. Eberwein, Häck.','Zeug.: Chr. Immergrün, Kil. Dornfeld'],'123',
         [P(B,'Heinr.','Pfannkuch','Schust.',stand='led.'),P(VB,'Andr.','Pfannkuch'),P(BT,'Ther.','Eberwein'),P(VT,'Frz.','Eberwein','Häck.'),P(Z,'Chr.','Immergrün'),P(Z,'Kil.','Dornfeld')])]:
        nn=[]
        for i,t in enumerate(zz):
            z=b.zeile(y,([(110,tag)] if i==0 else [])+[(400,t)]+([(1790,nr)] if i==0 else []))
            if i: z['text']='\t'+z['text']; z['spalten']=[.055,z['x0']]
            nn.append(z['n']); y+=112
        y+=70; liste.append(eintrag('Trauung',nn,iso,nr,pp,'Traubuch'))
    return b,liste

def eintrag(art,zeilen,iso,nr,pp,rel,**k):
    return {'id':eid(f'{rel}{iso}{nr}{zeilen[0]}'),'art':art,'zeilen':zeilen,'datum':iso,'hausnummer':nr,'personen':pp,'bemerkung':None,**k}

# Besitzer, Gewerbe und Anschläge wie im Brandkataster B VII 4 und 5 um 1828
HAEUSER=[[('13','Pet. Hollerbach','Bckr.',[('Wohnhaus','150 fl.'),('Stallung','30 fl.')]),
  ('17','Mart. Falkner','',[('Wohnhaus','350 fl.'),('Scheuer','100 fl.'),('Stallung','40 fl.')]),
  ('24','Joh. Ackerbühl','Häck.',[('Wohnhaus','350 fl.'),('Scheuer','50 fl.'),('Stallung','dto.')]),
  ('28','Heinr. Birkenstock','Bckr.',[('Wohnhaus','450 fl.'),('Scheuer','100 fl.')]),
  ('31','Casp. Wiesengrund','Mezg.',[('Wohnhaus','350 fl.'),('Scheuer','50 fl.'),('Stallung','dto.')]),
  ('43','Andr. Steinhübel','Bttn.',[('Wohnhaus','400 fl.'),('Scheuer','[?150] fl.'),('Stallung','40 fl.')]),
  ('61','Frd. Immergrün','Bauer',[('Wohnhaus','450 fl.'),('Scheuer','150 fl.'),('Stallung','70 fl.')]),
  ('66','Andr. Kestenholz','Mezg.',[('Wohnhaus','450 fl.')]),
  ('67','Seb. Immergrün','Schust.',[('Wohnhaus','300 fl.'),('Scheuer','50 fl.'),('Stallung','30 fl.')])],
 [('68','Andr. Steinhübel','Häck.',[('Wohnhaus','400 fl.'),('Stallung','40 fl.')]),
  ('85','Casp. Grasmück','Schnd.',[('Wohnhaus','450 fl.'),('Scheuer','200 fl.')]),
  ('99','Pet. Falkner','',[('Wohnhaus','300 fl.'),('Scheuer','150 fl.'),('Stallung','80 fl.')]),
  ('102','Mart. Falkner','Mktsch.',[('Wohnhaus','400 fl.'),('Scheuer','200 fl.'),('gr. Stallung','70 fl.'),('kl. Stallung','30 fl.')]),
  ('108','Matth. Mohrenweiser|u. Jos. Pfannkuch','Wagn.|Bauer',[('Wohnhaus','200 fl.'),('Nebengeb.','dto.'),('Scheuer','110 fl.')]),
  ('123','Andr. Pfannkuch','Häck.',[('Wohnhaus','150 fl.'),('Scheuer','dto.')]),
  ('128','Frd. Immergrün','Wagn.',[('Wohnhaus','200 fl.'),('Stallung','30 fl.')]),
  ('135','Chr. Immergrün','Häck.',[('Wohnhaus','300 fl.'),('Scheuer','50 fl.')]),
  ('138','Casp. Grasmück','',[('Wohnhaus','300 fl.'),('Scheuer','200 fl.')])]]
SPALTEN=[130,370,1010,1290,1680]
def haeuserverzeichnis(haeuser,rel):
    b=Blatt('la-belle-aurore',62,0); liste=[]
    b.zeile(220,[(420,'Verzeichniß der Häuser zu Haselbronn')],74); b.zeile(320,[(900,'1828')],70)
    b.zeile(430,list(zip(SPALTEN,['Hs. Nr.','Besitzer','Gewerbe','Gebäude','Anschlag'])),54)
    y=540
    for nr,wer,beruf,geb in haeuser:
        wer,beruf=wer.split('|'),beruf.split('|'); nn=[]
        for i,(g,w) in enumerate(geb):
            zellen=[nr if i==0 else '',wer[i] if i<len(wer) else '',beruf[i] if i<len(beruf) else '',g,w]
            voll=[(x,t) for x,t in zip(SPALTEN,zellen) if t]
            z=b.zeile(y,voll); z['text']='\t'.join(zellen); z['spalten']=[round(x/b.b,4) for x in SPALTEN]
            nn.append(z['n']); y+=84
        y+=26
        pp=[]
        for i,(w,g) in enumerate(zip(wer,beruf)):
            vor,name=w.removeprefix('u. ').rsplit(' ',1); p=P('Besitzer',vor,name,g)
            if i: p['folge']='gemeinsam'
            pp.append(p)
        werte,letzter=[],''
        for i,(g,w) in enumerate(geb):
            letzter=letzter if w=='dto.' else w
            werte.append({'id':'l-'+eid(f'{rel}{nr}{i}')[2:],'werte':{'f-gebaeude':g,'f-anschlag':letzter}})
        liste.append(eintrag('Brandkataster',nn,'1828',nr,pp,rel,listen={'l-gebaeude':werte}))
    assert y<HO-40,y
    return b,liste

def bittschrift():
    b=Blatt('homemade-apple',50,0); y=300
    for x,t in [(1050,'Haselbronn, d. 3. Novbr. 1828.'),(0,''),(190,'Wohllöbl. Schultheißenamt!'),(0,''),
        (260,'Unterzeichneter bittet gehorsamst, daß ihm'),(190,'erlaubt werde, an seinem Hs. Nr. 102 in der'),
        (190,'Lindengasse einen Nebenbau aufzuführen, da die'),(190,'alte Stallung baufällig u. b. letzten Hochwasser'),
        (190,'sehr beschädigt worden ist. Die Kosten v. ohng.'),(190,'[?150] fl. 30 kr. trägt er selbst. Der Nachbar Andr.'),
        (190,'Zaunkönig hat nichts dagegen einzuwenden.'),(0,''),(260,'In Erwartung günst. Antwort verharret'),
        (900,'Ew. Wohlgeb. ergebenster'),(1050,'Mart. Falkner,'),(1050,'Mktsch. u. Gastwirth')]:
        if t: b.zeile(y,[(x,t)]); y+=128
        else: y+=70
    return b

def gemeinderechnung():
    b=Blatt('la-belle-aurore',58,0,3000,2100,True)
    for links,kopf,zz in [(130,'Einnahmen 1828',[('Pacht v. d. Gemeindewiese','42 fl.'),('v. Mart. Falkner, Standgeld','6 fl. 15 kr.'),('v. d. Müller Pet. Ackerbühl','18 fl.'),('Holzgeld, 1. Quart.','27 fl. 40 kr.'),('dto. 2. Quart.','19 fl. 5 kr.'),('Strafgelder','3 fl. 30 kr.'),('Bürgergeld v. Nic. Falkner','10 fl.'),('Sa.','126 fl. 30 kr.')]),
                          (1620,'Ausgaben 1828',[('d. Schullehrer, Besold.','48 fl.'),('f. Kerzen u. Oel','4 fl. 12 kr.'),('d. Zimmerm. Frz. Dornfeld','11 fl. 20 kr.'),('d. Nachtwächter','15 fl.'),('f. d. Armenhaus, Brod','7 fl. 48 kr.'),('d. Bttn. Andr. Steinhübel','2 fl. 10 kr.'),('Botenlohn','1 fl.'),('Sa.','89 fl. 30 kr.')])]:
        b.zeile(290,[(links+320,kopf)],72); y=470
        for t,w in zz:
            b.zeile(y,[(links,t),(links+870,w)]); y+=165
    for z in b.zeilen: z['seite_teil']='links' if z['x0']<.5 else 'rechts'
    return b

BUERGER='''Bürgeraufnahmen in Haselbronn
1829
Tag\tNamen\tHs. Nr.\tBürgergeld
12. Jan.\tJoh. Gg. Falkner, Metzg., v. hier, wohnt b. s. Vetter Mart. Falkner\t17\t10 fl.
3. März\tNic. Birkenstock, Bauer, v. hier\t14\tdto.
\tdess. Ehefrau [?Kunig.] geb. Lindacker, v. Mühlheim\t\t15 fl.
26. Mai\tHeinr. Pfannkuch, Schust., v. hier, S. d. Andr. Pfannkuch\t123\t10 fl.
4. Aug.\tMatth. Mohrenweiser, Wagn., v. hier\t108\tdto.
17. Nov.\tJac. Silberhorn, Bttn., v. Mühlheim, b. Andr. Steinhübel in Arbeit\t43\t20 fl.'''

HINWEISE={
 'Taufbuch/Seite 1':['Heinrich Birkenstock gehört zu Haus 28 (die Ziffer ist verwischt); „dto.“ meint den Beruf darüber, Bäcker.','Kath. geb. Falkner und Martin Falkner stehen auf derselben Seite, ob sie verwandt sind, sagt die Quelle nicht.'],
 'Taufbuch/Seite 2':['Am 19. April 1825 fehlt die Hausnummer; gemeint ist Haus 24 (Eltern wie am 4. Januar 1824).','Friedrich Immergrün, Wagner, Haus 128, ist nicht der Bauer in Haus 61.'],
 'Traubuch/Seite 1':['Joh. Gg. Falkner ist ein Sohn des Marktschiffers Martin Falkner, Haus 102.','Dorothea Hollerbach ist die Witwe des am 27. Januar 1826 verstorbenen Joseph Hollerbach, Haus 108.','„dieselben“ meint die Zeugen der Trauung davor: Johann Ackerbühl und Franz Dornfeld.'],
 'Sterbebuch/Seite 1':['Peter Falkner ist das am 30. Juli 1824 getaufte Kind.','Georg Immergrün ist das am 2. Februar 1826 getaufte Kind.','Der Beruf des Matth. Kestenholz ist unter einem Tintenfleck nicht lesbar.','Marg. Grasmück steht ohne Hausnummer.'],
 'Häuserverzeichnis/Seite 1':['Martin Falkner, Haus 17, ist ein anderer als der Marktschiffer in Haus 102.','Andreas Steinhübel, Büttner, Haus 43, ist ein anderer als der Häcker in Haus 68.','Friedrich Immergrün, Bauer, Haus 61, ist ein anderer als der Wagner in Haus 128.'],
 'Häuserverzeichnis/Seite 2':['Haus 108: Matthäus Mohrenweiser hat 1827 in das Haus eingeheiratet und besitzt es gemeinsam mit Joseph Pfannkuch.','Caspar Grasmück, Haus 138, ist ein anderer als der Schneider in Haus 85.'],
 'Briefe/Bittschrift':['Der Nebenbau steht 1831 im Brandkataster B VII 4 (Haus 102, 150 fl.).'],
 'Gemeinderechnung/Seite 1':['Doppelseite: links Einnahmen, rechts Ausgaben. Die Summen stimmen.','Peter Ackerbühl ist der Müller in Haus 1, Andreas Steinhübel der Büttner in Haus 43.'],
 'Bürgerbuch/Seite 1':['Seite ohne Bild.','Der Vetter Martin Falkner in Haus 17 zeigt, dass es zwei Männer dieses Namens gibt.'],
}
ANDERE={ # Seiten ohne Einträge: Personen und Häuser von Hand
 'Briefe/Bittschrift':[('Martin','Falkner','Marktschiffer und Gastwirt','102'),('Andreas','Zaunkönig',None,None)],
 'Gemeinderechnung/Seite 1':[('Martin','Falkner','Marktschiffer','102'),('Peter','Ackerbühl','Müller','1'),('Nikolaus','Falkner',None,None),('Franz','Dornfeld','Zimmermann',None),('Andreas','Steinhübel','Büttner','43')],
 'Bürgerbuch/Seite 1':[('Johann Georg','Falkner','Metzger','17'),('Martin','Falkner',None,'17'),('Nikolaus','Birkenstock','Bauer','14'),('Kunigunde','Lindacker',None,'14'),('Heinrich','Pfannkuch','Schuster','123'),('Andreas','Pfannkuch',None,'123'),('Matthäus','Mohrenweiser','Wagner','108'),('Jakob','Silberhorn','Büttner','43'),('Andreas','Steinhübel','Büttner','43')],
}
KURZ={'Anna':'Anna','Marg.':'Margaretha','Joh.':'Johann','Kath.':'Katharina','Casp.':'Caspar','Barb.':'Barbara','Seb.':'Sebastian',
 'Wlb.':'Walburga','Mart.':'Martin','Elis.':'Elisabeth','Pet.':'Peter','Magd.':'Magdalena','Heinr.':'Heinrich','Ros.':'Rosina',
 'Andr.':'Andreas','Ther.':'Theresia','Mich.':'Michael','Apol.':'Apollonia','Val.':'Valentin','Frd.':'Friedrich','Jos.':'Joseph',
 'Dor.':'Dorothea','Kil.':'Kilian','Matth.':'Matthäus','Gg.':'Georg','Nic.':'Nikolaus','Phil.':'Philipp','Kunig.':'Kunigunde','Frz.':'Franz',
 'Häck.':'Häcker','Schnd.':'Schneider','Schust.':'Schuster','Mktsch.':'Marktschiffer','Bckr.':'Bäcker','Bttn.':'Büttner','Mezg.':'Metzger',
 'Metzg.':'Metzger','Wagn.':'Wagner','Mohrenw.':'Mohrenweiser','led.':'ledig','Wwe.':'Witwe','Wittwer':'Witwer','dto.':'Bäcker'}
def lang(t,rolle=''):
    if not t: return None
    t=klar(t)
    if t=='Chr.': return 'Christina' if rolle==M else 'Christoph'
    return ' '.join(KURZ.get(w,w) for w in t.split()) or None

def seite(rel,quelle,jahr,b=None,liste=(),text=None):
    txt=text or '\n'.join(z['text'] for z in b.zeilen)
    (HIER/rel).parent.mkdir(parents=True,exist_ok=True)
    (HIER/f'{rel}.txt').write_text(txt+'\n','utf-8',newline='\n')
    if b: b.speichern(HIER/f'{rel}.jpg')
    a={'seite':rel,'bild':f'{rel}.jpg' if b else None,'abschrift':f'{rel}.txt','quelle':quelle,'ort':'Haselbronn','jahr':jahr}
    if b and b.doppelt: a['doppelseite']=True
    if liste:
        a['eintraege']=[{'zeilen':e['zeilen'],'datum':e['datum'],'haus_geschrieben':e['hausnummer'],
            'haus':'24' if e['datum']=='1825-04-19' else klar(e['hausnummer']) if e['hausnummer'] else None,
            'personen':[{'rolle':p['rolle'],'vorname':lang(p.get('vorname'),p['rolle']),'name':lang(p.get('name')),'beruf':lang(p.get('beruf')),'zusatz':lang(p.get('stand'))} for p in e['personen']]} for e in liste]
    else:
        a['personen']=[dict(zip(('vorname','name','beruf','haus'),p)) for p in ANDERE[rel]]
    a['hinweise']=HINWEISE[rel]
    if b: a['zeilenlage']=[{k:z[k] for k in('n','y','x0','x1','seite_teil') if k in z} for z in b.zeilen]
    if LESEPULT:
        ab=LESEPULT/'Haselbronn'; ordner,name=rel.split('/')
        s={'schema':1,'seite_kopf':quelle,'zeilen':[],'eintraege':list(liste),'status':'bearbeitung'}
        if b:
            s.update(bild=f'{name}.jpg',foto=f'{rel}.jpg',arbeitskopie=f'_bilder/{rel}.jpg',zeilen=b.zeilen)
            if b.doppelt: s.update(doppelseite=True,bund=.5)
        else: s['zeilen']=[{'n':i+1,'text':t} for i,t in enumerate(txt.split('\n'))]
        for z in s['zeilen']: z['id']='z-'+hashlib.md5(f"{rel}{z['n']}".encode()).hexdigest()[:8]
        p=ab/f'{rel}.json'; p.parent.mkdir(parents=True,exist_ok=True); p.write_text(json.dumps(s,ensure_ascii=False,indent=1),'utf-8')
    return a

def main():
    aus=[]
    for rel,quelle,kopf,jahr,js,e,art,schrift,gr,dick in [
        ('Taufbuch/Seite 1','Taufbuch','Taufen in Haselbronn','1824','1824',taufen1,'Taufe','mrs-saint-delafield',76,1),
        ('Taufbuch/Seite 2','Taufbuch','Taufen in Haselbronn','1825 und 1826','1825–1826',taufen2,'Taufe','mrs-saint-delafield',76,1),
        ('Sterbebuch/Seite 1','Sterbebuch','Gestorbene in Haselbronn','1825 und 1826','1825–1826',sterbe,'Tod','herr-von-muellerhoff',80,0)]:
        messen(schrift,gr,e)
        b,l=registerseite(kopf,jahr,e,art,schrift,gr,dick,rel); aus.append(seite(rel,quelle,js,b,l))
    b,l=trauungen(); aus.append(seite('Traubuch/Seite 1','Traubuch','1827',b,l))
    for i,h in enumerate(HAEUSER,1):
        rel=f'Häuserverzeichnis/Seite {i}'; b,l=haeuserverzeichnis(h,rel); aus.append(seite(rel,'Häuserverzeichnis','1828',b,l))
    aus.append(seite('Briefe/Bittschrift','Bittschrift an das Schultheißenamt','1828',bittschrift()))
    aus.append(seite('Gemeinderechnung/Seite 1','Gemeinderechnung','1828',gemeinderechnung()))
    aus.append(seite('Bürgerbuch/Seite 1','Bürgerbuch, Aufnahmen','1829',text=BUERGER))
    ab={'alles_erfunden':True,'abkuerzungen':KURZ|{'Chr.':'Christoph (Mann) oder Christina (Frau)','dto.':'dasselbe wie darüber'},'seiten':aus}
    (HIER/'seiten.json').write_text(json.dumps(ab,ensure_ascii=False,indent=1)+'\n','utf-8',newline='\n')
    if LESEPULT:
        a=LESEPULT/'Haselbronn'
        (a/'projekt.json').write_text(json.dumps({'titel':'Haselbronn','muster':'frei','zusaetze':['eintraege']},ensure_ascii=False),'utf-8')
        (a/'_aufbereitung').mkdir(exist_ok=True)
        (a/'_aufbereitung/regeln.json').write_text(json.dumps({'zaehlungen':[{'name':'Zählung 1817','von':1817,'bis':None}]},ensure_ascii=False),'utf-8')
main()
