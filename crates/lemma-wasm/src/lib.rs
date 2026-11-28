//! WebAssembly bindings for the Lemma core. The UI loads this in a Web Worker
//! (BLUEPRINT §1.2). Keep this crate to binding code only; logic belongs in `lemma-core`.

use wasm_bindgen::prelude::*;

/// Engine version string, shown in the app's About box.
#[wasm_bindgen]
pub fn engine_version() -> String {
    lemma_core::ENGINE_VERSION.to_string()
}

/// Evaluates one expression in linear notation (e.g. `12.5[kN]/250[mm²]`), optionally
/// converting to `result_unit`. Returns the displayed result, or the diagnostics if there is none.
#[wasm_bindgen]
pub fn evaluate(expression: &str, result_unit: Option<String>) -> String {
    let results = lemma_core::evaluate_regions(
        &[format!("{expression}=")],
        result_unit.as_deref(),
        &lemma_core::Settings::default(),
    );
    let r = &results[0];
    r.display.clone().unwrap_or_else(|| r.messages.join("\n"))
}
