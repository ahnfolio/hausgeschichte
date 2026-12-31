//! Was an der Anordnung und den eigenen Fenstern geschieht.

use iced::{Point, Rectangle, Size, Task, window};

use super::{
    Anordnung, Bereich, EINER_BLEIBT, Eigenes, FENSTER_MIN, Fensterlage, GRIFF_IM_FENSTER, Seite,
    Sicht, ziel_bei,
};
use crate::app::{App, Message};

#[derive(Debug, Clone, PartialEq)]
pub enum Nachricht {
    /// Am Schieber gezogen.
    Masse(Anordnung),
    /// Schieber losgelassen.
    Merken,
    /// Menü am Namen auf und zu.
    Menue(Option<Bereich>),
    Stellen {
        bereich: Bereich,
        an: Bereich,
        seite: Seite,
    },
    /// Eigenes Fenster; `punkt`: wo der Griff losgelassen wurde, im Hauptfenster gerechnet.
    Loesen {
        bereich: Bereich,
        punkt: Option<Point>,
        groesse: Option<Size>,
    },
    /// Zurück ins Hauptfenster.
    Heim(Bereich),
    Standard,
    /// Der Griff eines eigenen Fensters wird gezogen; Punkte in diesem Fenster gerechnet.
    ZugAussen {
        bereich: Bereich,
        punkt: Point,
    },
    ZugAussenLos {
        bereich: Bereich,
        start: Point,
        punkt: Point,
    },
    ZugAbbrechen,
    /// In ein eigenes Fenster geklickt, während im Hauptfenster ein Dialog wartet.
    HauptVor,
}

/// Ereignisse der Fenster.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FensterArt {
    Groesse(Size),
    Skalierung(f32),
    Ort(Point),
}

/// Punkt `p` eines Fensters mit der Lage `ort` auf dem ganzen Schreibtisch. macOS rechnet dort
/// für alle Bildschirme in denselben Punkten, Windows und Linux in Bildpunkten.
fn global(ort: Point, p: Point, skalierung: f32) -> Point {
    let s = if cfg!(target_os = "macos") {
        1.0
    } else {
        skalierung
    };
    Point::new((ort.x + p.x) * s, (ort.y + p.y) * s)
}

/// Umkehrung von [`global`] für die Ecke eines Fensters.
fn lokal(g: Point, skalierung: f32) -> Point {
    if cfg!(target_os = "macos") || skalierung <= 0.0 {
        g
    } else {
        Point::new(g.x / skalierung, g.y / skalierung)
    }
}

/// Zeigt gerade ein Bildschirm diesen Punkt? Unter Linux sorgt der Schreibtisch selbst dafür,
/// dass ein neues Fenster zu sehen ist.
#[cfg(windows)]
fn auf_bildschirm(p: Point) -> bool {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromPoint};
    let p = POINT {
        x: p.x as i32,
        y: p.y as i32,
    };
    // SAFETY: Der Aufruf bekommt nur Werte.
    unsafe { !MonitorFromPoint(p, MONITOR_DEFAULTTONULL).is_null() }
}

#[cfg(target_os = "macos")]
fn auf_bildschirm(p: Point) -> bool {
    #[repr(C)]
    struct CgPoint {
        x: f64,
        y: f64,
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGGetDisplaysWithPoint(p: CgPoint, max: u32, ids: *mut u32, n: *mut u32) -> i32;
    }
    let (mut id, mut n) = (0u32, 0u32);
    let p = CgPoint {
        x: f64::from(p.x),
        y: f64::from(p.y),
    };
    // SAFETY: Beide Zeiger zeigen auf eigene Variablen; `max` ist 1.
    let ok = unsafe { CGGetDisplaysWithPoint(p, 1, &mut id, &mut n) } == 0;
    !ok || n > 0
}

#[cfg(not(any(windows, target_os = "macos")))]
fn auf_bildschirm(_: Point) -> bool {
    true
}

/// Symbol der Fenster (Windows, Linux); unter macOS kommt es aus der App.
const SYMBOL: &[u8] = include_bytes!("../../../../packaging/linux/hausgeschichte.png");

pub fn fenster_einstellungen(size: Size, min: Size, ort: Option<Point>) -> window::Settings {
    window::Settings {
        size,
        min_size: Some(min),
        position: ort.map_or(window::Position::Default, window::Position::Specific),
        icon: window::icon::from_file_data(SYMBOL, None).ok(),
        // Erst `Message::FensterSchliessen`: Ein laufender Download hört dann auf, und ein
        // eigenes Fenster gibt seinen Bereich zurück.
        exit_on_close_request: false,
        // Gleicher Name wie die `.desktop`-Datei: So findet der Schreibtisch das Symbol.
        #[cfg(target_os = "linux")]
        platform_specific: window::settings::PlatformSpecific {
            application_id: "io.github.joberndo.hausgeschichte".into(),
            ..Default::default()
        },
        ..window::Settings::default()
    }
}

impl App {
    /// Start des Programms: [`App::neu`] mit dem Hauptfenster.
    pub fn starten() -> (App, Task<Message>) {
        let (mut app, task) = App::neu();
        let (id, auf) = window::open(fenster_einstellungen(
            Size::new(1440.0, 900.0),
            Size::new(800.0, 560.0),
            None,
        ));
        app.lage.haupt = Some(id);
        (app, Task::batch([auf.discard(), task]))
    }

    pub fn titel_von(&self, id: window::Id) -> String {
        let name = self.lage.eigene.get(&id).and_then(|e| {
            let teile = crate::shell::teile(self.projekt()?)?;
            let t = teile.iter().find(|t| t.mass.bereich == e.bereich)?;
            Some(t.mass.name)
        });
        match name {
            Some(n) => format!("{n} – {}", self.titel()),
            None => self.titel(),
        }
    }

    pub fn ansicht_von(&self, id: window::Id) -> iced::Element<'_, Message> {
        match self.lage.eigene.get(&id) {
            Some(e) => self.fenster_ansicht(e.bereich),
            None => self.view(),
        }
    }

    /// Das eigene Fenster von `b`, wenn es offen ist.
    pub fn fenster_id(&self, b: Bereich) -> Option<window::Id> {
        self.lage.fenster_von(b).map(|(id, _)| id)
    }

    pub fn anordnung(&self, s: Sicht) -> &Anordnung {
        self.aktualisierung.einstellungen.anordnung.von(s)
    }

    fn haupt_skalierung(&self) -> f32 {
        let s = self.lage.haupt_skalierung;
        if s > 0.0 { s } else { 1.0 }
    }

    /// Ist `id` das Hauptfenster? In Tests ist keins gemeldet, dann ist es jedes nicht eigene.
    fn ist_hauptfenster(&self, id: window::Id) -> bool {
        match self.lage.haupt {
            Some(h) => h == id,
            None => !self.lage.eigene.contains_key(&id),
        }
    }

    /// Öffnet und schließt eigene Fenster, bis sie zur Anordnung der offenen Sicht passen. Unter
    /// „Datei“ bleiben sie stehen.
    pub(crate) fn fenster_abgleichen(&mut self) -> Task<Message> {
        let sicht = self.projekt().map(|p| p.sicht());
        let soll = sicht.map(|s| (s, self.anordnung(s)));
        if self.lage.eigene.is_empty() && soll.is_none_or(|(_, a)| a.fenster.is_empty()) {
            return Task::none();
        }
        let soll = soll.map(|(s, a)| (s, a.clone()));
        let bleibt = |e: &Eigenes| {
            (soll.as_ref())
                .is_some_and(|(s, a)| *s == e.sicht && a.fenster.contains_key(&e.bereich))
        };
        let zu: Vec<window::Id> = (self.lage.eigene.iter())
            .filter(|(_, e)| !bleibt(e))
            .map(|(id, _)| *id)
            .collect();
        let mut tasks = Vec::new();
        for id in zu {
            self.lage.eigene.remove(&id);
            tasks.push(window::close(id));
        }
        let Some((sicht, soll)) = soll else {
            return Task::batch(tasks);
        };
        for (b, l) in &soll.fenster {
            if self.lage.fenster_von(*b).is_some() {
                continue;
            }
            let ort = l.ort.map(|(x, y)| Point::new(x, y));
            // Der Bildschirm von neulich ist nicht da: zurück ins Hauptfenster.
            if ort.is_some_and(|o| !auf_bildschirm(o + GRIFF_IM_FENSTER)) {
                let mut a = self.anordnung(sicht).clone();
                a.zurueckholen(*b);
                self.anordnung_setzen(sicht, a);
                continue;
            }
            let skalierung = self.haupt_skalierung();
            let (id, auf) = window::open(fenster_einstellungen(
                Size::new(l.breite, l.hoehe),
                FENSTER_MIN,
                ort.map(|o| lokal(o, skalierung)),
            ));
            self.lage.eigene.insert(
                id,
                Eigenes {
                    sicht,
                    bereich: *b,
                    skalierung,
                    ort: None,
                },
            );
            tasks.push(auf.discard());
        }
        Task::batch(tasks)
    }

    /// Ein Fenster ist offen: Skalierung und Lage erfragen.
    pub(crate) fn fenster_offen(&mut self, id: window::Id) -> Task<Message> {
        let skalierung =
            window::scale_factor(id).map(move |f| Message::Fenster(id, FensterArt::Skalierung(f)));
        let gewuenscht = (self.lage.eigene.get(&id))
            .and_then(|e| self.anordnung(e.sicht).fenster.get(&e.bereich)?.ort);
        // Auf einem Bildschirm mit anderer Skalierung läge es sonst daneben.
        let hin = match gewuenscht {
            Some((x, y)) => window::scale_factor(id)
                .then(move |f| window::move_to(id, lokal(Point::new(x, y), f))),
            None => Task::none(),
        };
        let ort = window::position(id)
            .and_then(move |p| Task::done(Message::Fenster(id, FensterArt::Ort(p))));
        skalierung.chain(hin).chain(ort)
    }

    pub(crate) fn fenster_ereignis(&mut self, id: window::Id, art: FensterArt) {
        if let FensterArt::Skalierung(f) = art
            && !(f > 0.0 && f.is_finite())
        {
            return;
        }
        let Some(e) = self.lage.eigene.get_mut(&id) else {
            // Sonst von einem schon geschlossenen eigenen Fenster.
            if self.ist_hauptfenster(id) {
                match art {
                    FensterArt::Groesse(_) => {}
                    FensterArt::Skalierung(f) => self.lage.haupt_skalierung = f,
                    FensterArt::Ort(p) => self.lage.haupt_ort = Some(p),
                }
            }
            return;
        };
        match art {
            FensterArt::Skalierung(f) => e.skalierung = f,
            FensterArt::Ort(p) => e.ort = Some(p),
            FensterArt::Groesse(_) => {}
        }
        let e = *e;
        let alle = &mut self.aktualisierung.einstellungen.anordnung;
        let Some(l) = (alle.von_mut(e.sicht)).and_then(|a| a.fenster.get_mut(&e.bereich)) else {
            return;
        };
        let alt = *l;
        if let FensterArt::Groesse(s) = art
            && s.width > 0.0
            && s.height > 0.0
        {
            (l.breite, l.hoehe) = (s.width, s.height);
        }
        if let Some(o) = e.ort {
            let g = global(o, Point::ORIGIN, e.skalierung);
            // Verkleinert liegt es unter Windows weit draußen.
            if g.x > -30000.0 {
                l.ort = Some((g.x, g.y));
            }
        }
        self.lage.ungemerkt |= *l != alt;
    }

    /// Speichert Lage und Größe der eigenen Fenster, wenn sie sich geändert haben. Kommt mit
    /// dem Takt, nicht bei jedem Ereignis.
    pub(crate) fn fenster_merken(&mut self) {
        if std::mem::take(&mut self.lage.ungemerkt) {
            self.einstellungen_speichern();
        }
    }

    /// Das Fenster `id` soll schließen: ein eigenes gibt seinen Bereich zurück, mit dem
    /// Hauptfenster endet das Programm.
    pub(crate) fn fenster_schliessen(&mut self, id: window::Id) -> Task<Message> {
        if let Some(e) = self.lage.eigene.get(&id) {
            return self.anordnung_nachricht(Nachricht::Heim(e.bereich));
        }
        if self.ist_hauptfenster(id) {
            self.fenster_merken();
            return self.beenden();
        }
        Task::none()
    }

    fn anordnung_setzen(&mut self, s: Sicht, a: Anordnung) {
        self.lage.menue = None;
        if *self.anordnung(s) != a {
            self.aktualisierung.einstellungen.anordnung.setzen(s, a);
            self.lage.ungemerkt = false;
            self.einstellungen_speichern();
        }
    }

    /// Punkt des eigenen Fensters `e` im Hauptfenster.
    fn im_hauptfenster(&self, e: &Eigenes, p: Point) -> Option<Point> {
        let g = global(e.ort?, p, e.skalierung);
        let s = self.haupt_skalierung();
        let haupt = global(self.lage.haupt_ort?, Point::ORIGIN, s);
        Some(lokal(Point::new(g.x - haupt.x, g.y - haupt.y), s))
    }

    pub(crate) fn anordnung_nachricht(&mut self, n: Nachricht) -> Task<Message> {
        use Nachricht as N;
        let Some(sicht) = self.projekt().map(|p| p.sicht()) else {
            return Task::none();
        };
        let mut a = self.anordnung(sicht).clone();
        match n {
            N::Masse(neu) => {
                let alle = &mut self.aktualisierung.einstellungen.anordnung;
                if let Some(a) = alle.von_mut(sicht) {
                    a.breiten = neu.breiten;
                    a.hoehen = neu.hoehen;
                }
            }
            N::Merken => self.einstellungen_speichern(),
            N::Menue(b) => self.lage.menue = b,
            N::Stellen { bereich, an, seite } => {
                if a.stellen(bereich, an, seite) {
                    self.anordnung_setzen(sicht, a);
                }
            }
            N::Loesen {
                bereich,
                punkt,
                groesse,
            } => {
                let groesse = groesse
                    .or_else(|| {
                        let f = self.lage.flaeche.borrow();
                        let r = f.bereiche.iter().find(|(b, _)| *b == bereich)?.1;
                        Some(r.size())
                    })
                    .unwrap_or(Size::new(640.0, 760.0));
                let ort = punkt.zip(self.lage.haupt_ort).map(|(p, o)| {
                    let g = global(o, p - GRIFF_IM_FENSTER, self.haupt_skalierung());
                    (g.x, g.y)
                });
                let lage = Fensterlage {
                    breite: groesse.width.max(FENSTER_MIN.width),
                    hoehe: groesse.height.max(FENSTER_MIN.height),
                    ort,
                };
                if a.auskoppeln(bereich, lage) {
                    self.anordnung_setzen(sicht, a);
                } else {
                    self.lage.menue = None;
                    self.melden(EINER_BLEIBT.t(), false);
                }
            }
            N::Heim(b) => {
                a.zurueckholen(b);
                self.anordnung_setzen(sicht, a);
            }
            N::Standard => self.anordnung_setzen(sicht, sicht.standard()),
            N::ZugAussen { bereich, punkt } => {
                let Some((id, e)) = self.lage.fenster_von(bereich) else {
                    return Task::none();
                };
                // Wayland verrät keine Lage: dann verschiebt der Griff das Fenster.
                if e.ort.is_none() {
                    return window::drag(id);
                }
                self.lage.zug = self.im_hauptfenster(&e, punkt).map(|p| (bereich, p));
            }
            N::ZugAussenLos {
                bereich,
                start,
                punkt,
            } => {
                self.lage.zug = None;
                let Some((id, e)) = self.lage.fenster_von(bereich) else {
                    return Task::none();
                };
                let (Some(p), Some(ort)) = (self.im_hauptfenster(&e, punkt), e.ort) else {
                    return Task::none();
                };
                let (drin, ziel) = {
                    let f = self.lage.flaeche.borrow();
                    (
                        Rectangle::with_size(f.fenster).contains(p),
                        ziel_bei(&f.bereiche, bereich, p),
                    )
                };
                if !drin {
                    return window::move_to(id, ort + (punkt - start));
                }
                if let Some((an, seite)) = ziel
                    && a.stellen(bereich, an, seite)
                {
                    self.anordnung_setzen(sicht, a);
                }
            }
            N::ZugAbbrechen => self.lage.zug = None,
            N::HauptVor => return self.lage.haupt.map_or_else(Task::none, window::gain_focus),
        }
        Task::none()
    }
}
