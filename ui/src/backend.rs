//! Aufrufe der Tauri-Befehle aus `src-tauri/src/lib.rs`.

use chrono::NaiveDate;
use kern::Eintrag;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::json;
use serde_wasm_bindgen::Serializer;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_namespace = ["window", "__TAURI__", "core"])]
    async fn invoke(befehl: &str, argumente: JsValue) -> Result<JsValue, JsValue>;
}

async fn rufe<T: DeserializeOwned>(befehl: &str, argumente: impl Serialize) -> Result<T, String> {
    let argumente = argumente
        .serialize(&Serializer::json_compatible())
        .map_err(|e| e.to_string())?;
    let antwort = invoke(befehl, argumente)
        .await
        .map_err(|e| e.as_string().unwrap_or_else(|| format!("{e:?}")))?;
    serde_wasm_bindgen::from_value(antwort).map_err(|e| e.to_string())
}

pub async fn liste() -> Result<Vec<Eintrag>, String> {
    rufe("liste", json!({})).await
}

pub async fn speichern(eintrag: &Eintrag) -> Result<(), String> {
    rufe("speichern", json!({ "eintrag": eintrag })).await
}

/// `false`, wenn die Rückfrage abgebrochen wurde.
pub async fn loeschen(eintrag: &Eintrag) -> Result<bool, String> {
    rufe("loeschen", json!({ "eintrag": eintrag })).await
}

/// `false`, wenn der Dateidialog abgebrochen wurde.
pub async fn exportieren(endung: &str, von: Option<NaiveDate>) -> Result<bool, String> {
    rufe("exportieren", json!({ "endung": endung, "von": von })).await
}

/// Anzahl (neu, übersprungen) oder `None`, wenn der Dateidialog abgebrochen wurde.
pub async fn importieren() -> Result<Option<(usize, usize)>, String> {
    rufe("importieren", json!({})).await
}
