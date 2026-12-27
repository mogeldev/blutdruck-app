//! Startseite: Schnellerfassung, Durchschnitt der letzten 7 Tage und alle Einträge nach Tag.

use chrono::{Days, Local, Locale, NaiveDate, TimeDelta};
use kern::{Art, Eintrag, Messung, Schnitt};
use leptos::prelude::*;

use crate::App;

/// SVG statt «♥»: Android zeigt das Zeichen als rotes Emoji an, die Farbe der Stufe ginge verloren.
const HERZ: &str = include_str!("../icons/herz.svg");

#[component]
pub fn Verlauf(app: App) -> impl IntoView {
    let neu = move |art| {
        let zeitpunkt = Local::now().naive_local();
        app.oeffnen(Eintrag {
            id: None,
            zeitpunkt,
            art,
            notiz: None,
        });
    };
    let neue_messung = move |_| {
        neu(Art::Messung(Messung {
            sys: 0,
            dia: 0,
            puls: None,
        }))
    };
    let neue_tablette = move |_| {
        let medikament = app.eintraege.with(|liste| letztes_medikament(liste));
        neu(Art::Einnahme { medikament });
    };
    view! {
        <main>
            <h1>"Verlauf"</h1>
            <div class="reihe">
                <button on:click=neue_messung><span aria-hidden="true" inner_html=HERZ />" Messung"</button>
                <button class="tablette" on:click=neue_tablette>"💊  Tablette"</button>
            </div>
            {move || app.eintraege.with(|liste| uebersicht(liste))}
            {move || app.eintraege.with(|liste| tage(app, liste))}
        </main>
    }
}

fn letztes_medikament(liste: &[Eintrag]) -> Option<String> {
    liste.iter().find_map(|e| match &e.art {
        Art::Einnahme { medikament } => medikament.clone(),
        Art::Messung(_) => None,
    })
}

fn uebersicht(liste: &[Eintrag]) -> impl IntoView + use<> {
    let seit = Local::now().naive_local() - TimeDelta::days(7);
    let woche = liste
        .iter()
        .filter(|e| e.zeitpunkt >= seit)
        .filter_map(Eintrag::messung);
    let (titel, wert) = match Schnitt::aus(woche) {
        None => ("Ø letzte 7 Tage".to_string(), "–".to_string()),
        Some(s) => {
            let puls = s.puls.map(|p| format!("  ·  Puls {p}")).unwrap_or_default();
            (
                format!("Ø letzte 7 Tage ({})", s.anzahl_text()),
                format!("{} / {}{puls}", s.sys, s.dia),
            )
        }
    };
    let letzte_tablette = liste.iter().find(|e| e.messung().is_none()).map(|e| {
        let tag = relativer_tag(e.zeitpunkt.date()).map_or_else(
            || e.zeitpunkt.format("%d.%m.").to_string(),
            str::to_lowercase,
        );
        format!("Letzte Tablette\n{tag} {}", e.zeitpunkt.format("%H:%M"))
    });
    view! {
        <div class="uebersicht">
            <div><span class="hinweis">{titel}</span><strong>{wert}</strong></div>
            <span class="hinweis">{letzte_tablette}</span>
        </div>
    }
}

fn tage(app: App, liste: &[Eintrag]) -> impl IntoView + use<> {
    if liste.is_empty() {
        return view! {
            <p class="leer">"Noch keine Einträge."<br />"Tippe auf «Messung» oder «Tablette»."</p>
        }
        .into_any();
    }
    liste
        .chunk_by(|a, b| a.zeitpunkt.date() == b.zeitpunkt.date())
        .map(|tag| {
            let datum = tag[0].zeitpunkt.date();
            let titel = relativer_tag(datum).map_or_else(
                || {
                    datum
                        .format_localized("%A, %-d. %B %Y", Locale::de_CH)
                        .to_string()
                },
                str::to_string,
            );
            let zeilen = tag.iter().map(|e| zeile(app, e.clone())).collect_view();
            view! { <section><h2>{titel}</h2>{zeilen}</section> }
        })
        .collect_view()
        .into_any()
}

fn zeile(app: App, e: Eintrag) -> impl IntoView {
    let (farbe, symbol, titel, zusatz) = match &e.art {
        Art::Messung(m) => (
            format!("stufe-{}", m.stufe()),
            HERZ,
            format!("{} / {}", m.sys, m.dia),
            m.puls.map(|p| format!("Puls {p}")),
        ),
        Art::Einnahme { medikament } => (
            "einnahme".into(),
            "💊",
            "Tablette eingenommen".into(),
            medikament.clone(),
        ),
    };
    let untertitel: Vec<_> = zusatz.into_iter().chain(e.notiz.clone()).collect();
    view! {
        <button class="eintrag" on:click=move |_| app.oeffnen(e.clone())>
            <time>{e.zeitpunkt.format("%H:%M").to_string()}</time>
            <div class=farbe>
                <span class="symbol" aria-hidden="true" inner_html=symbol />
                <strong>{titel}</strong>
                <span class="hinweis">{untertitel.join("  ·  ")}</span>
            </div>
        </button>
    }
}

fn relativer_tag(datum: NaiveDate) -> Option<&'static str> {
    let heute = Local::now().date_naive();
    if datum == heute {
        Some("Heute")
    } else if datum + Days::new(1) == heute {
        Some("Gestern")
    } else {
        None
    }
}
