//! Endless German-English vocabulary drill

mod app;
mod drill;
mod ui;
mod vocab;
#[cfg(target_arch = "wasm32")]
pub mod web;

use anyhow::Context as _;

use app::App;

/// Builds the app, loading the embedded vocabulary dataset.
fn new_app() -> anyhow::Result<App> {
    let entries = vocab::load().context("failed to parse the embedded vocabulary dataset")?;
    Ok(App::new(entries))
}

/// Runs the application: opens the main window and blocks until it closes.
#[cfg(not(target_arch = "wasm32"))]
pub fn run() -> anyhow::Result<()> {
    use design_system::Theme;
    use design_system::egui::EguiTheme;

    tracing::info!("german-teacher started");
    let app = new_app()?;
    let options = eframe::NativeOptions::default();
    eframe::run_native(
        "german-teacher",
        options,
        Box::new(|cc| {
            Theme::signal_dark().apply(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
    .map_err(|err| anyhow::anyhow!(err.to_string()))
    .context("failed to run german-teacher window")
}
