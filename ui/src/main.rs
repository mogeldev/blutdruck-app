//! Oberfläche der Blutdruck-App (WASM im Android-WebView). Daten und Dateien verwaltet `src-tauri`.

mod backend;
mod daten;
mod maske;
mod verlauf;

use kern::Eintrag;
use leptos::{ev, prelude::*};
use wasm_bindgen_futures::spawn_local;

use crate::{daten::Daten, maske::Maske, verlauf::Verlauf};

#[derive(Clone, Copy)]
struct App {
    /// Alle Einträge, neuste zuerst.
    eintraege: RwSignal<Vec<Eintrag>>,
    /// Der Eintrag in der Eingabemaske; `None`, wenn sie geschlossen ist.
    offen: RwSignal<Option<Eintrag>>,
}

impl App {
    fn laden(self) {
        spawn_local(async move {
            match backend::liste().await {
                Ok(liste) => self.eintraege.set(liste),
                Err(e) => meldung(&format!("Daten nicht lesbar:\n{e}")),
            }
        });
    }

    /// Öffnet die Maske mit eigenem Verlaufseintrag, damit die Zurück-Taste sie schliesst.
    fn oeffnen(self, eintrag: Eintrag) {
        let history = window().history().expect("history");
        history.push_state(&"maske".into(), "").expect("pushState");
        self.offen.set(Some(eintrag));
    }

    fn schliessen(self) {
        // löst `popstate` aus
        window().history().expect("history").back().expect("back");
    }
}

fn meldung(text: &str) {
    let _ = window().alert_with_message(text);
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Verlauf,
    Daten,
}

#[component]
fn Oberflaeche() -> impl IntoView {
    let app = App {
        eintraege: RwSignal::default(),
        offen: RwSignal::default(),
    };
    let tab = RwSignal::new(Tab::Verlauf);
    app.laden();
    let _ = window_event_listener(ev::popstate, move |_| app.offen.set(None));

    let knopf = move |ziel: Tab, titel, symbol| {
        view! {
            <button
                aria-current=move || (tab.get() == ziel).then_some("page")
                on:click=move |_| tab.set(ziel)
            >
                <span aria-hidden="true" inner_html=symbol />
                {titel}
            </button>
        }
    };
    view! {
        <div inert=move || app.offen.with(Option::is_some)>
            {move || match tab.get() {
                Tab::Verlauf => view! { <Verlauf app /> }.into_any(),
                Tab::Daten => view! { <Daten app /> }.into_any(),
            }}
            <nav>
                {knopf(Tab::Verlauf, "Verlauf", include_str!("../icons/tab_verlauf.svg"))}
                {knopf(Tab::Daten, "Daten", include_str!("../icons/tab_daten.svg"))}
            </nav>
        </div>
        {move || app.offen.get().map(|eintrag| view! { <Maske app eintrag /> })}
    }
}

fn main() {
    mount_to_body(Oberflaeche);
}
