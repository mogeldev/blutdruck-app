//! Export und Import der Daten.

use chrono::{Days, Local, Months, NaiveDate};
use leptos::prelude::*;
use wasm_bindgen_futures::spawn_local;

use crate::{App, backend, meldung};

#[component]
pub fn Daten(app: App) -> impl IntoView {
    let anzahl = move || {
        app.eintraege.with(|liste| {
            let messungen = liste.iter().filter(|e| e.messung().is_some()).count();
            let einnahmen = liste.len() - messungen;
            format!("{messungen} Messungen, {einnahmen} Tabletteneinnahmen gespeichert.")
        })
    };
    let zeitraum = RwSignal::new("30".to_string());
    view! {
        <main>
            <h1>"Daten"</h1>
            <p>{anzahl}</p>

            <h2>"Export"</h2>
            <button on:click=|_| exportieren("db", None)>"Datenbank exportieren (.db)"</button>
            <p class="hinweis">
                "Komplette SQLite-Datenbank als Sicherung – ideal zum Übertragen auf ein anderes Handy."
            </p>
            <button on:click=|_| exportieren("csv", None)>"Tabelle exportieren (.csv)"</button>
            <p class="hinweis">"Für Excel. Trennzeichen: Semikolon."</p>
            <label>
                <span class="hinweis">"Zeitraum für den Bericht"</span>
                <select bind:value=zeitraum>
                    <option value="30">"Letzte 30 Tage"</option>
                    <option value="90">"Letzte 90 Tage"</option>
                    <option value="365">"Letzte 12 Monate"</option>
                    <option value="alles">"Alles"</option>
                </select>
            </label>
            <button on:click=move |_| exportieren(
                "pdf",
                beginn(&zeitraum.get_untracked()),
            )>"Bericht exportieren (.pdf)"</button>
            <p class="hinweis">
                "Protokoll zum Ausdrucken oder für den Arzt: Durchschnittswerte, Verlaufsdiagramm und alle Einträge."
            </p>

            <h2>"Import"</h2>
            <button on:click=move |_| importieren(app)>"Datei importieren (.db oder .csv)"</button>
            <p class="hinweis">
                "Einträge werden zu den vorhandenen hinzugefügt. Bereits vorhandene (gleicher Zeitpunkt und gleiche Werte) werden übersprungen."
            </p>
        </main>
    }
}

/// Erster Tag des Zeitraums, der heute endet; `None` für alles.
fn beginn(zeitraum: &str) -> Option<NaiveDate> {
    let heute = Local::now().date_naive();
    match zeitraum {
        "30" => heute.checked_sub_days(Days::new(29)),
        "90" => heute.checked_sub_days(Days::new(89)),
        "365" => heute.checked_sub_months(Months::new(12))?.succ_opt(),
        _ => None,
    }
}

fn exportieren(endung: &'static str, von: Option<NaiveDate>) {
    spawn_local(async move {
        match backend::exportieren(endung, von).await {
            Ok(true) => meldung("Export gespeichert."),
            Ok(false) => {}
            Err(e) => meldung(&format!("Export fehlgeschlagen:\n{e}")),
        }
    });
}

fn importieren(app: App) {
    spawn_local(async move {
        match backend::importieren().await {
            Ok(Some((neu, uebersprungen))) => {
                app.laden();
                meldung(&format!(
                    "Import abgeschlossen:\n{neu} neue Einträge übernommen.\n\
                     {uebersprungen} bereits vorhanden oder ungültig (übersprungen)."
                ));
            }
            Ok(None) => {}
            Err(e) => meldung(&format!("Import fehlgeschlagen:\n{e}")),
        }
    });
}
