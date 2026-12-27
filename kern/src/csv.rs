//! CSV mit Semikolon als Trennzeichen (öffnet direkt in Excel mit Schweizer/deutschen Einstellungen).
//! Spalten: typ;datum;uhrzeit;sys;dia;puls;medikament;notiz

use anyhow::{Context, Result, bail};
use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime};
use csv::{ReaderBuilder, StringRecord, Trim, WriterBuilder};

use crate::{Art, Eintrag, Messung};

/// Damit Excel Umlaute korrekt anzeigt.
const BOM: &str = "\u{feff}";
const KOPF: [&str; 8] = [
    "typ",
    "datum",
    "uhrzeit",
    "sys",
    "dia",
    "puls",
    "medikament",
    "notiz",
];

pub fn schreiben(eintraege: &[Eintrag]) -> Result<Vec<u8>> {
    let mut sortiert: Vec<_> = eintraege.iter().collect();
    sortiert.sort_by_key(|e| e.zeitpunkt);

    let mut csv = WriterBuilder::new()
        .delimiter(b';')
        .from_writer(BOM.as_bytes().to_vec());
    csv.write_record(KOPF)?;
    for e in sortiert {
        let zahl = |z: Option<u16>| z.map(|z| z.to_string()).unwrap_or_default();
        let m = e.messung();
        let (typ, medikament) = match &e.art {
            Art::Messung(_) => ("messung", None),
            Art::Einnahme { medikament } => ("tablette", medikament.as_deref()),
        };
        csv.write_record([
            typ.to_string(),
            e.zeitpunkt.format("%Y-%m-%d").to_string(),
            e.zeitpunkt.format("%H:%M").to_string(),
            zahl(m.map(|m| m.sys)),
            zahl(m.map(|m| m.dia)),
            zahl(m.and_then(|m| m.puls)),
            entschaerfen(medikament),
            entschaerfen(e.notiz.as_deref()),
        ])?;
    }
    Ok(csv.into_inner()?)
}

pub fn lesen(datei: &[u8]) -> Result<Vec<Eintrag>> {
    let text = String::from_utf8_lossy(datei);
    let text = text.strip_prefix(BOM).unwrap_or(&text);
    // Falls die Datei mit Komma statt Semikolon gespeichert wurde (nur die Kopfzeile entscheidet)
    let kopfzeile = text.lines().next().unwrap_or_default();
    let trenner = if kopfzeile.contains(';') { b';' } else { b',' };
    let mut csv = ReaderBuilder::new()
        .delimiter(trenner)
        .flexible(true)
        .trim(Trim::All)
        .from_reader(text.as_bytes());

    let kopf: Vec<_> = csv.headers()?.iter().map(str::to_lowercase).collect();
    let spalten = KOPF.map(|name| kopf.iter().position(|k| k == name));
    if spalten[..3].contains(&None) {
        bail!("Unbekanntes CSV-Format (Spalten typ, datum, uhrzeit fehlen).");
    }

    let mut eintraege = Vec::new();
    for zeile in csv.records() {
        let zeile = zeile?;
        if zeile.iter().all(str::is_empty) {
            continue;
        }
        let nr = zeile.position().map_or(0, |p| p.line());
        eintraege.push(eintrag(&zeile, spalten).with_context(|| format!("Zeile {nr}"))?);
    }
    Ok(eintraege)
}

fn eintrag(zeile: &StringRecord, spalten: [Option<usize>; 8]) -> Result<Eintrag> {
    let [typ, datum, uhrzeit, sys, dia, puls, medikament, notiz] =
        spalten.map(|i| i.and_then(|i| zeile.get(i)).unwrap_or_default());

    let art = match typ.to_lowercase() {
        t if t.starts_with("mess") => {
            let (Ok(sys), Ok(dia)) = (sys.parse(), dia.parse()) else {
                bail!("SYS/DIA fehlt oder ist keine Zahl.");
            };
            let m = Messung {
                sys,
                dia,
                puls: puls.parse().ok(),
            };
            if !m.ist_gueltig() {
                bail!("Werte ausserhalb des gültigen Bereichs.");
            }
            Art::Messung(m)
        }
        t if t.starts_with("tab") || t.starts_with("einn") => Art::Einnahme {
            medikament: wiederherstellen(medikament),
        },
        _ => bail!("unbekannter Typ \"{typ}\"."),
    };
    Ok(Eintrag {
        id: None,
        zeitpunkt: zeitpunkt(datum, uhrzeit).context("ungültiges Datum/Uhrzeit.")?,
        art,
        notiz: wiederherstellen(notiz),
    })
}

fn zeitpunkt(datum: &str, uhrzeit: &str) -> Option<NaiveDateTime> {
    // %y vor %Y: sonst würde «02.01.26» als Jahr 26 gelesen
    let datum = ["%Y-%m-%d", "%d.%m.%y", "%d.%m.%Y"]
        .iter()
        .find_map(|f| NaiveDate::parse_from_str(datum, f).ok())
        .filter(|d| (1000..=9999).contains(&d.year()))?;
    let uhrzeit = ["%H:%M", "%H:%M:%S"]
        .iter()
        .find_map(|f| NaiveTime::parse_from_str(uhrzeit, f).ok())?;
    Some(datum.and_time(uhrzeit))
}

const FORMEL_START: [char; 4] = ['=', '+', '-', '@'];

/// Text, der mit = + - @ beginnt, würde Excel als Formel ausführen: mit ' davor entschärfen.
fn entschaerfen(text: Option<&str>) -> String {
    let text = text.unwrap_or_default();
    if text.starts_with(FORMEL_START) {
        format!("'{text}")
    } else {
        text.to_string()
    }
}

/// Gegenstück zu [`entschaerfen`]; leerer Text wird zu `None`.
fn wiederherstellen(text: &str) -> Option<String> {
    let text = text
        .strip_prefix('\'')
        .filter(|t| t.starts_with(FORMEL_START))
        .unwrap_or(text);
    (!text.is_empty()).then(|| text.to_string())
}
