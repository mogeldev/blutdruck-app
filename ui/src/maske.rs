//! Erfassen und Bearbeiten einer Messung oder Tabletteneinnahme.

use chrono::{Local, NaiveDateTime};
use kern::{Art, Eintrag, Messung};
use leptos::{ev, html, prelude::*};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::HtmlInputElement;

use crate::{App, backend, meldung};

/// Format von `<input type="datetime-local">`.
const ZEIT_FORMAT: &str = "%Y-%m-%dT%H:%M";

#[component]
pub fn Maske(app: App, eintrag: Eintrag) -> impl IntoView {
    let neu = eintrag.id.is_none();
    let was = if eintrag.messung().is_some() {
        "Messung"
    } else {
        "Tablette"
    };
    let titel = format!("{was} {}", if neu { "erfassen" } else { "bearbeiten" });

    let zeit = NodeRef::<html::Input>::new();
    let notiz = NodeRef::<html::Input>::new();
    let zeit_text = |t: NaiveDateTime| t.format(ZEIT_FORMAT).to_string();
    let jetzt = move |_| {
        if let Some(zeit) = zeit.get() {
            zeit.set_value(&zeit_text(Local::now().naive_local()));
        }
    };
    let (felder, art) = match &eintrag.art {
        Art::Messung(m) => messung(m, neu),
        Art::Einnahme { medikament } => einnahme(medikament.clone()),
    };

    let speichern = {
        let eintrag = eintrag.clone();
        move |e: ev::SubmitEvent| {
            e.prevent_default();
            if !gueltig(&event_target(&e)) {
                return;
            }
            let Ok(zeitpunkt) = NaiveDateTime::parse_from_str(&wert(zeit), ZEIT_FORMAT) else {
                return meldung("Bitte Datum und Uhrzeit eingeben.");
            };
            let eintrag = Eintrag {
                id: eintrag.id,
                zeitpunkt,
                art: art(),
                notiz: Some(wert(notiz)),
            };
            spawn_local(async move {
                match backend::speichern(&eintrag).await {
                    Ok(()) => fertig(app),
                    Err(e) => meldung(&format!("Speichern fehlgeschlagen:\n{e}")),
                }
            });
        }
    };

    let zeitpunkt = zeit_text(eintrag.zeitpunkt);
    let notiz_text = eintrag.notiz.clone();
    let loeschen = move |_| {
        let eintrag = eintrag.clone();
        spawn_local(async move {
            match backend::loeschen(&eintrag).await {
                Ok(true) => fertig(app),
                Ok(false) => {}
                Err(e) => meldung(&format!("Löschen fehlgeschlagen:\n{e}")),
            }
        });
    };

    view! {
        <div class="maske">
            <form novalidate on:submit=speichern>
                <h1>{titel}</h1>
                <div class="reihe">
                    <label>
                        "Zeitpunkt"
                        <input
                            type="datetime-local"
                            required
                            title="Bitte Datum und Uhrzeit eingeben."
                            node_ref=zeit
                            value=zeitpunkt
                        />
                    </label>
                    <button type="button" class="neutral" on:click=jetzt>"Jetzt"</button>
                </div>
                {felder}
                <label>
                    "Notiz (optional)"
                    <input
                        placeholder="z. B. nach dem Aufstehen, linker Arm"
                        node_ref=notiz
                        value=notiz_text
                    />
                </label>
                <button>"Speichern"</button>
                {(!neu)
                    .then(|| {
                        view! {
                            <button type="button" class="loeschen" on:click=loeschen>"Löschen"</button>
                        }
                    })}
            </form>
        </div>
    }
}

/// Eingabefelder und eine Funktion, die deren (geprüfte) Werte ausliest.
type Felder = (AnyView, Box<dyn Fn() -> Art>);

fn messung(m: &Messung, neu: bool) -> Felder {
    // nicht `[NodeRef::new(); 3]`: das wäre dreimal dieselbe Referenz
    let [sys, dia, puls] = std::array::from_fn(|_| NodeRef::<html::Input>::new());
    let text = |zahl: u16| if neu { String::new() } else { zahl.to_string() };
    if neu {
        sys.on_load(|feld| {
            // erst nach dem Einfügen in die Seite fokussierbar
            request_animation_frame(move || {
                let _ = feld.focus();
            });
        });
    }
    let feld =
        |name, platzhalter, bereich: std::ops::RangeInclusive<u16>, wert, pflicht, node_ref| {
            let (min, max) = bereich.into_inner();
            let leer = if pflicht { "" } else { " (oder leer bleiben)" };
            view! {
                <label>
                    {name}
                    <input
                        type="number"
                        inputmode="numeric"
                        enterkeyhint="next"
                        min=min
                        max=max
                        required=pflicht
                        placeholder=platzhalter
                        title=format!("{name} muss zwischen {min} und {max} liegen{leer}.")
                        node_ref=node_ref
                        value=wert
                    />
                </label>
            }
        };
    let ansicht = view! {
        <div class="reihe werte">
            {feld("SYS (oben)", "120", Messung::SYS, text(m.sys), true, sys)}
            {feld("DIA (unten)", "80", Messung::DIA, text(m.dia), true, dia)}
            {feld("Puls", "70", Messung::PULS, m.puls.map(text).unwrap_or_default(), false, puls)}
        </div>
    };
    // 0 bei fehlender Zahl lehnt das Backend ab, `gueltig` lässt sie gar nicht erst durch
    let zahl = |feld| wert(feld).parse().ok();
    let art = move || {
        Art::Messung(Messung {
            sys: zahl(sys).unwrap_or_default(),
            dia: zahl(dia).unwrap_or_default(),
            puls: zahl(puls),
        })
    };
    (ansicht.into_any(), Box::new(art))
}

fn einnahme(medikament: Option<String>) -> Felder {
    let feld = NodeRef::<html::Input>::new();
    let ansicht = view! {
        <label>
            "Medikament (optional)"
            <input placeholder="z. B. Amlodipin 5 mg" node_ref=feld value=medikament />
        </label>
    };
    (
        ansicht.into_any(),
        Box::new(move || Art::Einnahme {
            medikament: Some(wert(feld)),
        }),
    )
}

fn wert(feld: NodeRef<html::Input>) -> String {
    feld.get_untracked().map(|f| f.value()).unwrap_or_default()
}

/// Prüft die Felder des Formulars; beim ersten ungültigen erscheint eine Meldung.
/// (Die eingebauten Hinweise des Browsers zeigt der Android-WebView nicht an.)
fn gueltig(formular: &web_sys::Element) -> bool {
    let Ok(Some(feld)) = formular.query_selector("input:invalid") else {
        return true;
    };
    let feld: HtmlInputElement = feld.unchecked_into();
    meldung(&feld.title());
    let _ = feld.focus();
    false
}

fn fertig(app: App) {
    app.laden();
    app.schliessen();
}
