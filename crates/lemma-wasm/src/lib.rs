//! WebAssembly bindings for the Lemma core. The UI loads this in a Web Worker
//! (BLUEPRINT §1.2). Keep this crate to binding code only; logic belongs in `lemma-core`.

use wasm_bindgen::prelude::*;

/// Engine version string, shown in the app's About box.
#[wasm_bindgen]
pub fn engine_version() -> String {
    lemma_core::ENGINE_VERSION.to_string()
}
