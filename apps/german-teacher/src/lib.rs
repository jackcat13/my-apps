//! Endless German-English vocabulary drill

mod app;
mod drill;
mod ui;
mod vocab;

use anyhow::{Context as _, Result};
use design_system::Theme;
use design_system::egui::EguiTheme;

use app::App;

/// Runs the application: opens the main window and blocks until it closes.
pub fn run() -> Result<()> {
    tracing::info!("german-teacher started");
    let entries = vocab::load().context("failed to parse the embedded vocabulary dataset")?;
    let app = App::new(entries);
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
