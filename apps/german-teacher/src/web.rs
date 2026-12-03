//! Browser entry point for the wasm32 build, loaded by `index.html` via `wasm-bindgen`.
//!
//! There is no native `main`: the host page constructs a [`WebHandle`] and calls
//! [`WebHandle::start`] with the `<canvas>` element to render into.

use design_system::Theme;
use design_system::egui::EguiTheme;
use wasm_bindgen::JsValue;
use wasm_bindgen::prelude::wasm_bindgen;

/// Owns the running [`eframe::WebRunner`]; kept alive by the host page for the app's lifetime.
#[wasm_bindgen]
pub struct WebHandle {
    runner: eframe::WebRunner,
}

impl std::fmt::Debug for WebHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WebHandle").finish_non_exhaustive()
    }
}

impl Default for WebHandle {
    fn default() -> Self {
        Self::new()
    }
}

#[wasm_bindgen]
impl WebHandle {
    /// Creates an unstarted handle.
    #[wasm_bindgen(constructor)]
    #[must_use]
    pub fn new() -> Self {
        console_error_panic_hook::set_once();
        tracing_wasm::set_as_global_default();
        Self {
            runner: eframe::WebRunner::new(),
        }
    }

    /// Starts rendering `german-teacher` into `canvas`; resolves once the app stops.
    pub async fn start(&self, canvas: web_sys::HtmlCanvasElement) -> Result<(), JsValue> {
        let app = crate::new_app().map_err(|err| JsValue::from_str(&err.to_string()))?;
        self.runner
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(move |cc| {
                    Theme::signal_dark().apply(&cc.egui_ctx);
                    Ok(Box::new(app))
                }),
            )
            .await
    }
}
