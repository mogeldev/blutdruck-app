//! Zugriff auf die lokale SQLite-Datenbank (blutdruck.db).
//! Schema und Zeitformat sind dieselben wie in den App-Versionen 1.x.

use std::{collections::HashSet, path::Path};

use anyhow::{Result, bail};
use chrono::NaiveDateTime;
use rusqlite::{Connection, MAIN_DB, Row, params};

use crate::{Art, Eintrag, Messung, csv};

const ZEIT_FORMAT: &str = "%Y-%m-%dT%H:%M:%S";

const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS messung (
        id         INTEGER PRIMARY KEY AUTOINCREMENT,
        zeitpunkt  TEXT    NOT NULL,
        sys        INTEGER NOT NULL,
        dia        INTEGER NOT NULL,
        puls       INTEGER,
        notiz      TEXT
    );
    CREATE TABLE IF NOT EXISTS einnahme (
        id         INTEGER PRIMARY KEY AUTOINCREMENT,
        zeitpunkt  TEXT    NOT NULL,
        medikament TEXT,
        notiz      TEXT
    );
    CREATE INDEX IF NOT EXISTS ix_messung_zeit  ON messung(zeitpunkt);
    CREATE INDEX IF NOT EXISTS ix_einnahme_zeit ON einnahme(zeitpunkt);";

pub struct Db(Connection);

#[derive(Debug, PartialEq)]
pub struct Importiert {
    pub neu: usize,
    /// Bereits vorhanden oder ungültig.
    pub uebersprungen: usize,
}

impl Db {
    pub fn oeffnen(pfad: &Path) -> Result<Self> {
        let con = Connection::open(pfad)?;
        con.execute_batch(SCHEMA)?;
        Ok(Self(con))
    }

    /// Alle Einträge, neuste zuerst.
    pub fn alle(&self) -> Result<Vec<Eintrag>> {
        lesen(&self.0)?.into_iter().collect()
    }

    pub fn speichern(&self, e: &Eintrag) -> Result<()> {
        speichern(&self.0, e)
    }

    pub fn loeschen(&self, e: &Eintrag) -> Result<()> {
        let sql = match e.art {
            Art::Messung(_) => "DELETE FROM messung WHERE id = ?1",
            Art::Einnahme { .. } => "DELETE FROM einnahme WHERE id = ?1",
        };
        self.0.execute(sql, [e.id])?;
        Ok(())
    }

    /// Die komplette Datenbank als Inhalt einer .db-Datei.
    pub fn exportieren(&mut self) -> Result<Vec<u8>> {
        Ok(self.0.serialize(MAIN_DB)?.to_vec())
    }

    /// Führt die Einträge einer .db- oder .csv-Datei mit den vorhandenen zusammen (alles oder nichts).
    /// Doppelte Einträge (gleicher Zeitpunkt und gleiche Werte) werden übersprungen.
    pub fn importieren(&mut self, datei: &[u8]) -> Result<Importiert> {
        let (eintraege, ungueltig) = if datei.starts_with(b"SQLite format 3\0") {
            aus_datenbank(datei)?
        } else {
            (csv::lesen(datei)?, 0)
        };

        let mut vorhanden: HashSet<_> = self
            .alle()?
            .into_iter()
            .map(|e| (e.zeitpunkt, e.art))
            .collect();
        let mut ergebnis = Importiert {
            neu: 0,
            uebersprungen: ungueltig,
        };
        let tx = self.0.transaction()?;
        for e in eintraege {
            if vorhanden.insert((e.zeitpunkt, e.art.clone())) {
                speichern(&tx, &e)?;
                ergebnis.neu += 1;
            } else {
                ergebnis.uebersprungen += 1;
            }
        }
        tx.commit()?;
        Ok(ergebnis)
    }
}

fn speichern(con: &Connection, e: &Eintrag) -> Result<()> {
    let zeit = e.zeitpunkt.format(ZEIT_FORMAT).to_string();
    let notiz = nicht_leer(e.notiz.as_deref());
    // id NULL: SQLite vergibt eine neue
    match &e.art {
        Art::Messung(m) => {
            if !m.ist_gueltig() {
                bail!("Werte ausserhalb des gültigen Bereichs.");
            }
            con.execute(
                "INSERT INTO messung (id, zeitpunkt, sys, dia, puls, notiz) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT (id) DO UPDATE SET zeitpunkt = ?2, sys = ?3, dia = ?4, puls = ?5, notiz = ?6",
                params![e.id, zeit, m.sys, m.dia, m.puls, notiz],
            )?
        }
        Art::Einnahme { medikament } => con.execute(
            "INSERT INTO einnahme (id, zeitpunkt, medikament, notiz) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (id) DO UPDATE SET zeitpunkt = ?2, medikament = ?3, notiz = ?4",
            params![e.id, zeit, nicht_leer(medikament.as_deref()), notiz],
        )?,
    };
    Ok(())
}

/// Liest eine fremde blutdruck.db. Ungültige Zeilen werden nur gezählt,
/// sonst könnte eine kaputte Datei die ganze App lahmlegen.
fn aus_datenbank(datei: &[u8]) -> Result<(Vec<Eintrag>, usize)> {
    let mut con = Connection::open_in_memory()?;
    con.deserialize_read_exact(MAIN_DB, datei, datei.len(), false)?;
    let tabellen: i64 = con.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN ('messung', 'einnahme')",
        [],
        |r| r.get(0),
    )?;
    if tabellen == 0 {
        bail!("Die Datei enthält keine Blutdruck-Daten.");
    }
    con.execute_batch(SCHEMA)?; // ergänzt eine allenfalls fehlende Tabelle

    let zeilen = lesen(&con)?;
    let gesamt = zeilen.len();
    let gueltig: Vec<_> = zeilen
        .into_iter()
        .flatten()
        .filter(|e| e.messung().is_none_or(Messung::ist_gueltig))
        .collect();
    let ungueltig = gesamt - gueltig.len();
    Ok((gueltig, ungueltig))
}

fn lesen(con: &Connection) -> Result<Vec<Result<Eintrag>>> {
    let mut abfrage = con.prepare(
        "SELECT 'm' AS typ, id, zeitpunkt, notiz, sys, dia, puls, NULL AS medikament FROM messung
         UNION ALL
         SELECT 'e', id, zeitpunkt, notiz, NULL, NULL, NULL, medikament FROM einnahme
         ORDER BY zeitpunkt DESC, typ DESC, id",
    )?;
    let zeilen = abfrage.query_and_then([], eintrag)?.collect();
    Ok(zeilen)
}

fn eintrag(r: &Row) -> Result<Eintrag> {
    let text = |spalte| -> Result<Option<String>> {
        Ok(nicht_leer(r.get::<_, Option<String>>(spalte)?.as_deref()).map(str::to_string))
    };
    Ok(Eintrag {
        id: r.get("id")?,
        zeitpunkt: NaiveDateTime::parse_from_str(&r.get::<_, String>("zeitpunkt")?, ZEIT_FORMAT)?,
        art: if r.get::<_, String>("typ")? == "m" {
            Art::Messung(Messung {
                sys: r.get("sys")?,
                dia: r.get("dia")?,
                puls: r.get("puls")?,
            })
        } else {
            Art::Einnahme {
                medikament: text("medikament")?,
            }
        },
        notiz: text("notiz")?,
    })
}

fn nicht_leer(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|t| !t.is_empty())
}
