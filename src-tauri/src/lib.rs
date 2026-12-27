//! Android-Teil der Blutdruck-App: Tauri-Befehle für die Oberfläche, Datenbank und Dateidialoge.

use std::{
    io::Write,
    sync::{Mutex, MutexGuard, PoisonError},
};

use chrono::{Local, NaiveDate};
use kern::{
    Eintrag, csv,
    db::{Db, Importiert},
    pdf,
};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
use tauri_plugin_fs::{FsExt, OpenOptions};

/// Fehler als Text für die Oberfläche.
#[derive(serde::Serialize)]
struct Fehler(String);

impl<E: Into<anyhow::Error>> From<E> for Fehler {
    fn from(e: E) -> Self {
        Self(format!("{:#}", e.into()))
    }
}

type Ergebnis<T> = Result<T, Fehler>;

struct Daten(Mutex<Db>);

impl Daten {
    fn db(&self) -> MutexGuard<'_, Db> {
        // Eine Panik lässt keine halbe Transaktion zurück, die Verbindung bleibt brauchbar
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[tauri::command]
fn liste(daten: State<Daten>) -> Ergebnis<Vec<Eintrag>> {
    Ok(daten.db().alle()?)
}

#[tauri::command]
fn speichern(daten: State<Daten>, eintrag: Eintrag) -> Ergebnis<()> {
    Ok(daten.db().speichern(&eintrag)?)
}

/// Löscht den Eintrag nach Rückfrage; `false` bei Abbruch.
#[tauri::command(async)]
fn loeschen(app: AppHandle, daten: State<Daten>, eintrag: Eintrag) -> Ergebnis<bool> {
    let was = match eintrag.messung() {
        Some(m) => format!("die Messung {}/{}", m.sys, m.dia),
        None => "die Tabletteneinnahme".into(),
    };
    let wann = eintrag.zeitpunkt.format("%d.%m.%Y %H:%M");
    let bestaetigt = app
        .dialog()
        .message(format!("Soll {was} vom {wann} gelöscht werden?"))
        .title("Löschen?")
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Löschen".into(),
            "Abbrechen".into(),
        ))
        .blocking_show();
    if bestaetigt {
        daten.db().loeschen(&eintrag)?;
    }
    Ok(bestaetigt)
}

/// Schreibt die Daten in eine vom Benutzer gewählte Datei; `false` bei Abbruch.
#[tauri::command(async)]
fn exportieren(
    app: AppHandle,
    daten: State<Daten>,
    endung: &str,
    von: Option<NaiveDate>,
) -> Ergebnis<bool> {
    let jetzt = Local::now();
    let inhalt = match endung {
        "db" => daten.db().exportieren()?,
        "csv" => csv::schreiben(&daten.db().alle()?)?,
        "pdf" => pdf::bericht(&daten.db().alle()?, von, jetzt.date_naive())?,
        _ => return Err(anyhow::anyhow!("Unbekanntes Format {endung}").into()),
    };
    let name = format!("blutdruck_{}.{endung}", jetzt.format("%Y-%m-%d_%H%M"));
    let Some(ziel) = app.dialog().file().set_file_name(name).blocking_save_file() else {
        return Ok(false);
    };
    let mut datei = app
        .fs()
        .open(ziel, OpenOptions::new().write(true).truncate(true).clone())?;
    datei.write_all(&inhalt)?;
    Ok(true)
}

/// Liest eine vom Benutzer gewählte Datei ein: (neu, übersprungen) oder `None` bei Abbruch.
#[tauri::command(async)]
fn importieren(app: AppHandle, daten: State<Daten>) -> Ergebnis<Option<(usize, usize)>> {
    let Some(quelle) = app.dialog().file().blocking_pick_file() else {
        return Ok(None);
    };
    let datei = app.fs().read(quelle)?;
    let Importiert { neu, uebersprungen } = daten.db().importieren(&datei)?;
    Ok(Some((neu, uebersprungen)))
}

#[tauri::mobile_entry_point]
fn start() {
    tauri::Builder::default()
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // Gleicher Ort wie in den Versionen 1.x, damit ein Update die Daten behält
            let ordner = app.path().app_data_dir()?.join("files");
            std::fs::create_dir_all(&ordner)?;
            app.manage(Daten(Mutex::new(Db::oeffnen(
                &ordner.join("blutdruck.db"),
            )?)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            liste,
            speichern,
            loeschen,
            exportieren,
            importieren
        ])
        .run(tauri::generate_context!())
        .expect("App konnte nicht gestartet werden");
}
