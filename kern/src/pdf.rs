//! Blutdruck-Protokoll als PDF (A4): Übersicht, Verlaufsdiagramm und Tabelle aller Einträge.

use anyhow::{Context, Result, anyhow};
use chrono::{Locale, NaiveDate, NaiveDateTime, TimeDelta, Timelike};
use krilla::{
    Document,
    color::rgb,
    geom::{PathBuilder, Point, Rect},
    metadata::Metadata,
    num::NormalizedF32,
    page::PageSettings,
    paint::{Fill, LineJoin, Paint, Stroke, StrokeDash},
    surface::Surface,
    text::{Font, TextDirection},
};
use ttf_parser::Face;

use crate::{Art, Eintrag, Messung, Schnitt};

type Farbe = [u8; 3];

const BREITE: f32 = 595.0;
const HOEHE: f32 = 842.0;
const RAND: f32 = 40.0;
const RECHTS: f32 = BREITE - RAND;
const ZEILENHOEHE: f32 = 16.0;
const TABELLE_UNTEN: f32 = HOEHE - RAND - 20.0;
const ERSTE_ZEILE_SEITE_1: f32 = 418.0;
const ERSTE_ZEILE_FOLGESEITE: f32 = RAND + 26.0;

const TEXT: Farbe = [0x21, 0x21, 0x21];
const GRAU: Farbe = [0x75, 0x75, 0x75];
const LINIE: Farbe = [0xE0, 0xE0, 0xE0];
const FLAECHE: Farbe = [0xF6, 0xF6, 0xF6];
const ROT: Farbe = [0xC6, 0x28, 0x28];
const BLAU: Farbe = [0x1E, 0x5A, 0xA8];
const VIOLETT: Farbe = [0x5C, 0x6B, 0xC0];
/// Etwas dunkler als in der App, damit es gedruckt lesbar bleibt (Index = [`Messung::stufe`]).
const STUFEN: [Farbe; 4] = [
    [0x2E, 0x7D, 0x32],
    [0x9E, 0x77, 0x00],
    [0xE6, 0x51, 0x00],
    ROT,
];

// Spalten der Tabelle; SYS, DIA und Puls sind rechtsbündig
const SP_ZEIT: f32 = RAND + 66.0;
const SP_SYS: f32 = RAND + 136.0;
const SP_DIA: f32 = RAND + 174.0;
const SP_PULS: f32 = RAND + 212.0;
const SP_BEMERKUNG: f32 = RAND + 228.0;

/// Erstellt den Bericht über alle Einträge vom Tag `von` (ohne Angabe: vom ersten Eintrag) bis `heute`.
pub fn bericht(eintraege: &[Eintrag], von: Option<NaiveDate>, heute: NaiveDate) -> Result<Vec<u8>> {
    let von = von
        .or_else(|| eintraege.iter().map(|e| e.zeitpunkt.date()).min())
        .unwrap_or(heute);
    let mut liste: Vec<_> = eintraege
        .iter()
        .filter(|e| (von..=heute).contains(&e.zeitpunkt.date()))
        .collect();
    liste.sort_by_key(|e| e.zeitpunkt);

    let platz = |ab: f32| ((TABELLE_UNTEN - ab) / ZEILENHOEHE) as usize;
    let (erste, rest) = liste.split_at(liste.len().min(platz(ERSTE_ZEILE_SEITE_1)));
    let folgeseiten = rest.chunks(platz(ERSTE_ZEILE_FOLGESEITE));
    let seiten = 1 + folgeseiten.len();

    let schriften = Schriften::laden()?;
    let mut doc = Document::new();
    doc.set_metadata(
        Metadata::new()
            .title("Blutdruck-Protokoll".into())
            .creator("Blutdruck-App".into())
            .language("de-CH".into()),
    );
    let mut seite = |nr: usize, zeichnen: &dyn Fn(&mut Blatt)| -> Result<()> {
        let format = PageSettings::from_wh(BREITE, HOEHE).context("Seitenformat")?;
        let mut seite = doc.start_page_with(format);
        let mut blatt = Blatt {
            flaeche: seite.surface(),
            schriften: &schriften,
        };
        zeichnen(&mut blatt);
        let fuss = format!("Blutdruck-Protokoll   ·   Seite {nr} von {seiten}");
        blatt.text(
            &fuss,
            BREITE / 2.0,
            HOEHE - 24.0,
            Stil::neu(7.5, GRAU).mittig(),
        );
        drop(blatt); // schreibt die Zeichenfläche in die Seite
        seite.finish();
        Ok(())
    };

    seite(1, &|b| {
        b.text(
            "Blutdruck-Protokoll",
            RAND,
            RAND + 18.0,
            Stil::neu(20.0, TEXT).fett(),
        );
        let zeitraum = format!(
            "Zeitraum {} – {}   ·   erstellt am {}",
            von.format("%d.%m.%Y"),
            heute.format("%d.%m.%Y"),
            heute.format("%d.%m.%Y")
        );
        b.text(&zeitraum, RAND, RAND + 36.0, Stil::neu(9.5, GRAU));
        uebersicht(b, &liste);
        diagramm(b, &liste, 206.0, 372.0);
        if liste.is_empty() {
            b.text(
                "Keine Einträge im gewählten Zeitraum.",
                RAND,
                430.0,
                Stil::neu(10.0, GRAU),
            );
        } else {
            tabelle(b, erste, ERSTE_ZEILE_SEITE_1);
        }
    })?;
    for (i, zeilen) in folgeseiten.enumerate() {
        seite(i + 2, &|b| tabelle(b, zeilen, ERSTE_ZEILE_FOLGESEITE))?;
    }

    doc.finish()
        .map_err(|e| anyhow!("PDF konnte nicht erstellt werden: {e:?}"))
}

// ---------- Bausteine ----------

/// Alle Messungen mit ihrem Zeitpunkt.
fn messungen<'a>(liste: &[&'a Eintrag]) -> Vec<(NaiveDateTime, &'a Messung)> {
    liste
        .iter()
        .filter_map(|e| Some((e.zeitpunkt, e.messung()?)))
        .collect()
}

fn uebersicht(b: &mut Blatt, liste: &[&Eintrag]) {
    const OBEN: f32 = 92.0;
    const BOX_HOEHE: f32 = 58.0;
    const ABSTAND: f32 = 10.0;
    const BOX_BREITE: f32 = (BREITE - 2.0 * RAND - 3.0 * ABSTAND) / 4.0;

    let m = messungen(liste);
    let schnitt = |titel, stunden: std::ops::Range<u32>| {
        let auswahl = m
            .iter()
            .filter(|(t, _)| stunden.contains(&t.hour()))
            .map(|(_, m)| *m);
        match Schnitt::aus(auswahl) {
            None => (titel, "–".to_string(), "keine Messungen".to_string()),
            Some(s) => {
                let puls = s.puls.map(|p| format!("Puls {p} · ")).unwrap_or_default();
                (
                    titel,
                    format!("{} / {}", s.sys, s.dia),
                    puls + &s.anzahl_text(),
                )
            }
        }
    };
    let boxen = [
        schnitt("Ø gesamt", 0..24),
        schnitt("Ø morgens (bis 12 Uhr)", 0..12),
        schnitt("Ø abends (ab 18 Uhr)", 18..24),
        (
            "Tabletten",
            format!("{} ×", liste.len() - m.len()),
            "erfasste Einnahmen".to_string(),
        ),
    ];
    for (i, (titel, wert, info)) in boxen.iter().enumerate() {
        let x = RAND + i as f32 * (BOX_BREITE + ABSTAND);
        b.rechteck(x, OBEN, BOX_BREITE, BOX_HOEHE, 6.0, FLAECHE);
        b.text(titel, x + 9.0, OBEN + 15.0, Stil::neu(8.0, GRAU));
        b.text(wert, x + 9.0, OBEN + 35.0, Stil::neu(15.0, TEXT).fett());
        b.text(info, x + 9.0, OBEN + 49.0, Stil::neu(8.0, GRAU));
    }

    let hoechster = m.iter().rev().max_by_key(|(_, m)| m.sys);
    let tiefster = m.iter().min_by_key(|(_, m)| m.sys);
    if let (Some(max), Some(min)) = (hoechster, tiefster) {
        let wert = |(t, m): &(NaiveDateTime, &Messung)| {
            format!("{}/{} ({})", m.sys, m.dia, t.format("%d.%m. %H:%M"))
        };
        let text = format!(
            "Höchster Wert: {}     ·     Tiefster Wert: {}",
            wert(max),
            wert(min)
        );
        b.text(&text, RAND, OBEN + BOX_HOEHE + 17.0, Stil::neu(9.0, TEXT));
    }
    b.text(
        "Farben: grün = normal (< 130/85) · gelb = hoch-normal · orange = erhöht (≥ 140/90) · rot = deutlich erhöht (≥ 160/100)",
        RAND,
        OBEN + BOX_HOEHE + 31.0,
        Stil::neu(7.5, GRAU),
    );
}

fn diagramm(b: &mut Blatt, liste: &[&Eintrag], oben: f32, unten: f32) {
    b.text("Verlauf", RAND, oben, Stil::neu(11.0, TEXT).fett());
    legende(b, oben);

    let (links, oben, unten) = (RAND + 26.0, oben + 12.0, unten - 14.0);
    let m = messungen(liste);
    let (Some(&(mut t_min, _)), Some(&(mut t_max, _))) = (m.first(), m.last()) else {
        let mitte = (oben + unten) / 2.0;
        b.text(
            "Keine Messungen im Zeitraum.",
            links,
            mitte,
            Stil::neu(9.0, GRAU),
        );
        return;
    };

    // Wertebereich in 20er-Schritten (immer inkl. der Grenzwerte 90 und 140)
    let dia_min = m.iter().map(|(_, m)| m.dia).min().unwrap_or_default();
    let sys_max = m.iter().map(|(_, m)| m.sys).max().unwrap_or_default();
    let y_min = (dia_min.saturating_sub(10) / 20 * 20).min(80);
    let y_max = ((sys_max + 10).div_ceil(20) * 20).max(160);
    let y = |wert: u16| {
        unten - (f32::from(wert) - f32::from(y_min)) / f32::from(y_max - y_min) * (unten - oben)
    };

    if t_max - t_min < TimeDelta::days(1) {
        t_min -= TimeDelta::hours(12);
        t_max += TimeDelta::hours(12);
    }
    let spanne = t_max - t_min;
    let x = |t: NaiveDateTime| {
        let anteil = (t - t_min).num_seconds() as f32 / spanne.num_seconds() as f32;
        links + anteil * (RECHTS - links)
    };

    for wert in (y_min..=y_max).step_by(20) {
        b.linie(
            &[(links, y(wert)), (RECHTS, y(wert))],
            Strich::neu(0.5, LINIE),
        );
        let stil = Stil::neu(7.5, GRAU).rechts();
        b.text(&wert.to_string(), links - 5.0, y(wert) + 3.0, stil);
    }
    for (grenze, farbe) in [(140, ROT), (90, BLAU)] {
        let strich = Strich {
            deckkraft: 0.6,
            muster: &[4.0, 3.0],
            ..Strich::neu(0.8, farbe)
        };
        b.linie(&[(links, y(grenze)), (RECHTS, y(grenze))], strich);
    }

    // Tabletten als Striche am unteren Rand
    let tabletten = liste
        .iter()
        .filter(|e| e.messung().is_none())
        .map(|e| e.zeitpunkt);
    for t in tabletten.filter(|t| (t_min..=t_max).contains(t)) {
        b.linie(
            &[(x(t), unten), (x(t), unten - 7.0)],
            Strich::neu(1.2, VIOLETT),
        );
    }

    type Wert = fn(&Messung) -> u16;
    for (wert, farbe) in [((|m| m.sys) as Wert, ROT), (|m| m.dia, BLAU)] {
        let punkte: Vec<_> = m.iter().map(|(t, m)| (x(*t), y(wert(m)))).collect();
        b.linie(&punkte, Strich::neu(1.4, farbe));
        if punkte.len() <= 120 {
            for (px, py) in punkte {
                b.rechteck(px - 2.0, py - 2.0, 4.0, 4.0, 2.0, farbe);
            }
        }
    }

    b.linie(&[(links, unten), (RECHTS, unten)], Strich::neu(0.8, GRAU));
    let format = if spanne > TimeDelta::days(3) {
        "%d.%m."
    } else {
        "%d.%m. %H:%M"
    };
    for i in 0..=4 {
        let t = t_min + spanne * i / 4;
        let stil = Stil::neu(7.5, GRAU);
        let stil = match i {
            0 => stil,
            4 => stil.rechts(),
            _ => stil.mittig(),
        };
        b.text(&t.format(format).to_string(), x(t), unten + 11.0, stil);
    }
}

/// Zeichnet die Legende von rechts nach links.
fn legende(b: &mut Blatt, y: f32) {
    let waagrecht = [(0.0, -3.0), (12.0, -3.0)];
    let senkrecht = [(6.0, 1.0), (6.0, -7.0)];
    let gestrichelt = Strich {
        muster: &[3.0, 2.0],
        ..Strich::neu(1.4, GRAU)
    };
    let mut x = RECHTS;
    for (text, strich, form) in [
        ("Grenze 140/90", gestrichelt, waagrecht),
        ("Tablette", Strich::neu(1.2, VIOLETT), senkrecht),
        ("DIA", Strich::neu(1.4, BLAU), waagrecht),
        ("SYS", Strich::neu(1.4, ROT), waagrecht),
    ] {
        x -= b.schriften.normal.breite(text, 7.5);
        b.text(text, x, y, Stil::neu(7.5, GRAU));
        x -= 16.0;
        b.linie(&form.map(|(dx, dy)| (x + dx, y + dy)), strich);
        x -= 12.0;
    }
}

fn tabelle(b: &mut Blatt, eintraege: &[&Eintrag], oben: f32) {
    let kopf = oben - 16.0;
    let stil = Stil::neu(8.5, GRAU).fett();
    b.text("Datum", RAND, kopf, stil);
    b.text("Zeit", SP_ZEIT, kopf, stil);
    b.text("SYS", SP_SYS, kopf, stil.rechts());
    b.text("DIA", SP_DIA, kopf, stil.rechts());
    b.text("Puls", SP_PULS, kopf, stil.rechts());
    b.text("Bemerkung", SP_BEMERKUNG, kopf, stil);
    b.linie(
        &[(RAND, kopf + 5.0), (RECHTS, kopf + 5.0)],
        Strich::neu(0.8, GRAU),
    );

    let mut letzter_tag = None;
    for (i, e) in eintraege.iter().enumerate() {
        let y = oben + i as f32 * ZEILENHOEHE;
        let stil = Stil::neu(9.0, TEXT);
        let tag = e.zeitpunkt.date();
        if letzter_tag != Some(tag) {
            if letzter_tag.is_some() {
                let trenner = y - ZEILENHOEHE + 4.0;
                b.linie(
                    &[(RAND, trenner), (RECHTS, trenner)],
                    Strich::neu(0.6, LINIE),
                );
            }
            let datum = tag
                .format_localized("%a %d.%m.%y", Locale::de_CH)
                .to_string();
            b.text(&datum, RAND, y, stil);
            letzter_tag = Some(tag);
        }
        b.text(&e.zeitpunkt.format("%H:%M").to_string(), SP_ZEIT, y, stil);

        let notiz = e.notiz.as_deref();
        let (bemerkung, farbe) = match &e.art {
            Art::Messung(m) => {
                let stufe = m.stufe();
                let wert = Stil {
                    fett: stufe >= 2,
                    ..Stil::neu(9.0, STUFEN[stufe]).rechts()
                };
                b.text(&m.sys.to_string(), SP_SYS, y, wert);
                b.text(&m.dia.to_string(), SP_DIA, y, wert);
                if let Some(puls) = m.puls {
                    b.text(&puls.to_string(), SP_PULS, y, stil.rechts());
                }
                (notiz.unwrap_or_default().to_string(), GRAU)
            }
            Art::Einnahme { medikament } => {
                let medikament = medikament
                    .as_ref()
                    .map(|m| format!(": {m}"))
                    .unwrap_or_default();
                let notiz = notiz.map(|n| format!(" – {n}")).unwrap_or_default();
                (format!("Tablette{medikament}{notiz}"), VIOLETT)
            }
        };
        let x = SP_BEMERKUNG + 12.0;
        let bemerkung = b.schriften.normal.kuerzen(&bemerkung, RECHTS - x, 9.0);
        b.text(&bemerkung, x, y, Stil::neu(9.0, farbe));
    }
}

// ---------- Zeichnen ----------

fn farbe([r, g, b]: Farbe) -> Paint {
    rgb::Color::new(r, g, b).into()
}

struct Blatt<'a> {
    flaeche: Surface<'a>,
    schriften: &'a Schriften,
}

#[derive(Clone, Copy)]
struct Stil {
    groesse: f32,
    farbe: Farbe,
    fett: bool,
    /// Anteil der Textbreite links von der x-Position: 0 linksbündig, 0.5 mittig, 1 rechtsbündig.
    versatz: f32,
}

impl Stil {
    fn neu(groesse: f32, farbe: Farbe) -> Self {
        Self {
            groesse,
            farbe,
            fett: false,
            versatz: 0.0,
        }
    }
    fn fett(self) -> Self {
        Self { fett: true, ..self }
    }
    fn mittig(self) -> Self {
        Self {
            versatz: 0.5,
            ..self
        }
    }
    fn rechts(self) -> Self {
        Self {
            versatz: 1.0,
            ..self
        }
    }
}

#[derive(Clone, Copy)]
struct Strich {
    breite: f32,
    farbe: Farbe,
    deckkraft: f32,
    /// Leer: durchgezogen.
    muster: &'static [f32],
}

impl Strich {
    fn neu(breite: f32, farbe: Farbe) -> Self {
        Self {
            breite,
            farbe,
            deckkraft: 1.0,
            muster: &[],
        }
    }
}

impl Blatt<'_> {
    fn text(&mut self, text: &str, x: f32, y: f32, stil: Stil) {
        let schrift = if stil.fett {
            &self.schriften.fett
        } else {
            &self.schriften.normal
        };
        let x = x - stil.versatz * schrift.breite(text, stil.groesse);
        self.fuellen(stil.farbe);
        self.flaeche.draw_text(
            Point::from_xy(x, y),
            schrift.font.clone(),
            stil.groesse,
            text,
            false,
            TextDirection::LeftToRight,
        );
    }

    fn linie(&mut self, punkte: &[(f32, f32)], strich: Strich) {
        let mut pfad = PathBuilder::new();
        for (i, &(x, y)) in punkte.iter().enumerate() {
            if i == 0 {
                pfad.move_to(x, y)
            } else {
                pfad.line_to(x, y)
            }
        }
        // Ein einzelner Punkt ergibt keinen Pfad
        let Some(pfad) = pfad.finish() else { return };
        self.flaeche.set_fill(None);
        self.flaeche.set_stroke(Some(Stroke {
            paint: farbe(strich.farbe),
            width: strich.breite,
            line_join: LineJoin::Round,
            opacity: NormalizedF32::new(strich.deckkraft).unwrap_or(NormalizedF32::ONE),
            dash: (!strich.muster.is_empty()).then(|| StrokeDash {
                array: strich.muster.to_vec(),
                offset: 0.0,
            }),
            ..Default::default()
        }));
        self.flaeche.draw_path(&pfad);
    }

    /// Gefülltes Rechteck mit abgerundeten Ecken (Radius = halbe Seitenlänge: Kreis).
    fn rechteck(&mut self, x: f32, y: f32, breite: f32, hoehe: f32, radius: f32, farbe: Farbe) {
        let Some(r) = Rect::from_xywh(x, y, breite, hoehe) else {
            return;
        };
        let (l, o, re, u) = (r.left(), r.top(), r.right(), r.bottom());
        let k = radius * 0.4477; // Kontrollpunkte für einen Viertelkreis
        let mut p = PathBuilder::new();
        p.move_to(l + radius, o);
        p.line_to(re - radius, o);
        p.cubic_to(re - k, o, re, o + k, re, o + radius);
        p.line_to(re, u - radius);
        p.cubic_to(re, u - k, re - k, u, re - radius, u);
        p.line_to(l + radius, u);
        p.cubic_to(l + k, u, l, u - k, l, u - radius);
        p.line_to(l, o + radius);
        p.cubic_to(l, o + k, l + k, o, l + radius, o);
        p.close();
        let Some(pfad) = p.finish() else { return };
        self.fuellen(farbe);
        self.flaeche.draw_path(&pfad);
    }

    fn fuellen(&mut self, farbe: Farbe) {
        self.flaeche.set_stroke(None);
        self.flaeche.set_fill(Some(Fill {
            paint: self::farbe(farbe),
            ..Default::default()
        }));
    }
}

// ---------- Schrift ----------

struct Schriften {
    normal: Schrift,
    fett: Schrift,
}

struct Schrift {
    font: Font,
    masse: Face<'static>,
}

impl Schriften {
    fn laden() -> Result<Self> {
        Ok(Self {
            normal: Schrift::laden(include_bytes!("../fonts/OpenSans-Regular.ttf"))?,
            fett: Schrift::laden(include_bytes!("../fonts/OpenSans-Semibold.ttf"))?,
        })
    }
}

impl Schrift {
    fn laden(ttf: &'static [u8]) -> Result<Self> {
        Ok(Self {
            font: Font::new(ttf.into(), 0).context("Schrift nicht lesbar")?,
            masse: Face::parse(ttf, 0)?,
        })
    }

    fn breite(&self, text: &str, groesse: f32) -> f32 {
        let einheiten: u32 = text
            .chars()
            .map(|c| self.masse.glyph_index(c).unwrap_or_default())
            .map(|g| u32::from(self.masse.glyph_hor_advance(g).unwrap_or_default()))
            .sum();
        einheiten as f32 * groesse / f32::from(self.masse.units_per_em())
    }

    fn kuerzen(&self, text: &str, max: f32, groesse: f32) -> String {
        if self.breite(text, groesse) <= max {
            return text.to_string();
        }
        let mut kurz = text.to_string();
        while kurz.pop().is_some() && self.breite(&kurz, groesse) + self.breite("…", groesse) > max
        {
        }
        format!("{}…", kurz.trim_end())
    }
}
