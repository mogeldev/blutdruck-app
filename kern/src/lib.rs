//! Fachlogik der Blutdruck-App, unabhängig von der Oberfläche.

#[cfg(feature = "daten")]
pub mod csv;
#[cfg(feature = "daten")]
pub mod db;
#[cfg(feature = "daten")]
pub mod pdf;

use std::ops::RangeInclusive;

use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

/// Ein Eintrag im Verlauf: entweder eine Blutdruckmessung oder eine Tabletteneinnahme.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Eintrag {
    /// `None`, solange der Eintrag nicht gespeichert ist.
    pub id: Option<i64>,
    /// Lokale Zeit.
    pub zeitpunkt: NaiveDateTime,
    pub art: Art,
    pub notiz: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Art {
    Messung(Messung),
    Einnahme { medikament: Option<String> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Messung {
    pub sys: u16,
    pub dia: u16,
    pub puls: Option<u16>,
}

impl Eintrag {
    pub fn messung(&self) -> Option<&Messung> {
        match &self.art {
            Art::Messung(m) => Some(m),
            Art::Einnahme { .. } => None,
        }
    }
}

impl Messung {
    pub const SYS: RangeInclusive<u16> = 50..=300;
    pub const DIA: RangeInclusive<u16> = 30..=200;
    pub const PULS: RangeInclusive<u16> = 20..=250;

    pub fn ist_gueltig(&self) -> bool {
        Self::SYS.contains(&self.sys)
            && Self::DIA.contains(&self.dia)
            && self.puls.is_none_or(|p| Self::PULS.contains(&p))
    }

    /// Grobe Einstufung nach ESC/ESH-Grenzwerten (Praxismessung):
    /// 0 normal, 1 hoch-normal, 2 erhöht, 3 deutlich erhöht.
    pub fn stufe(&self) -> usize {
        match (self.sys, self.dia) {
            (160.., _) | (_, 100..) => 3,
            (140.., _) | (_, 90..) => 2,
            (130.., _) | (_, 85..) => 1,
            _ => 0,
        }
    }
}

/// Gerundete Durchschnittswerte mehrerer Messungen.
#[derive(Debug, PartialEq)]
pub struct Schnitt {
    pub anzahl: usize,
    pub sys: u16,
    pub dia: u16,
    pub puls: Option<u16>,
}

impl Schnitt {
    /// `None`, wenn es keine Messungen gibt.
    pub fn aus<'a>(messungen: impl IntoIterator<Item = &'a Messung>) -> Option<Self> {
        let m: Vec<_> = messungen.into_iter().collect();
        Some(Self {
            anzahl: m.len(),
            sys: mittel(m.iter().map(|m| m.sys))?,
            dia: mittel(m.iter().map(|m| m.dia))?,
            puls: mittel(m.iter().filter_map(|m| m.puls)),
        })
    }

    pub fn anzahl_text(&self) -> String {
        match self.anzahl {
            1 => "1 Messung".into(),
            n => format!("{n} Messungen"),
        }
    }
}

fn mittel(werte: impl Iterator<Item = u16>) -> Option<u16> {
    let (summe, n) = werte.fold((0.0, 0), |(s, n), w| (s + f64::from(w), n + 1));
    (n > 0).then(|| (summe / f64::from(n)).round() as u16)
}
