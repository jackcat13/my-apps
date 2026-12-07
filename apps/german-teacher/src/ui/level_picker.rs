//! The level picker: a 2x3 grid of CEFR level tiles.

use design_system::egui::EguiTheme;
use design_system::{ColorRole, Radius, SpacingStep, Theme, TypeStep};
use eframe::egui;

use crate::vocab::{Level, VocabularyEntry, for_level};

/// Tile width in points; the grid's content width is derived from this so the title block above
/// it can be centered over the same column instead of the full window width.
const TILE_WIDTH: f32 = 180.0;
const GRID_COLUMNS: usize = 2;

/// What the learner picked from the main menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerAction {
    /// Start drilling the given level.
    Start(Level),
    /// Browse the full vocabulary list.
    ViewAll,
}

/// Draws the grid and returns the picked [`PickerAction`] once a non-empty tile, or the "View all
/// vocabulary" button, is clicked. Stateless beyond the current frame: it reads eligibility
/// straight from the vocabulary each time it's shown.
pub fn ui(ui: &mut egui::Ui, theme: &Theme, entries: &[VocabularyEntry]) -> Option<PickerAction> {
    ui.add_space(theme.points(SpacingStep::Xl));

    let spacing = theme.points(SpacingStep::Md);
    // `egui::Grid` sizes itself to its content, not the full available width, so centering it
    // (and the title above it) with a plain `vertical_centered` leaves the title centered on the
    // window while the grid hugs the left edge. Pin both to the same fixed-width column instead,
    // and center that column as a whole.
    #[expect(
        clippy::cast_precision_loss,
        reason = "GRID_COLUMNS is a small compile-time constant, not user input"
    )]
    let content_width =
        TILE_WIDTH.mul_add(GRID_COLUMNS as f32, spacing * (GRID_COLUMNS - 1) as f32);
    let left_pad = ((ui.available_width() - content_width) / 2.0).max(0.0);

    let mut picked = None;
    ui.horizontal(|ui| {
        ui.add_space(left_pad);
        ui.vertical(|ui| {
            ui.set_width(content_width);
            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new("German Teacher")
                        .font(theme.font_id(TypeStep::Title))
                        .color(theme.color32(ColorRole::Accent)),
                );
                ui.label(
                    egui::RichText::new("Pick a level to start drilling")
                        .font(theme.font_id(TypeStep::Body))
                        .color(theme.color32(ColorRole::TextMuted)),
                );
            });
            ui.add_space(theme.points(SpacingStep::Lg));

            egui::Grid::new("level_grid")
                .num_columns(GRID_COLUMNS)
                .spacing(egui::vec2(spacing, spacing))
                .show(ui, |ui| {
                    for (index, level) in Level::ALL.into_iter().enumerate() {
                        let count = for_level(entries, level).len();
                        if tile(ui, theme, level, count) {
                            picked = Some(PickerAction::Start(level));
                        }
                        if index % GRID_COLUMNS == GRID_COLUMNS - 1 {
                            ui.end_row();
                        }
                    }
                });

            ui.add_space(theme.points(SpacingStep::Lg));
            ui.vertical_centered(|ui| {
                if ui
                    .add_sized(
                        [content_width, 36.0],
                        egui::Button::new("View all vocabulary"),
                    )
                    .clicked()
                {
                    picked = Some(PickerAction::ViewAll);
                }
            });
        });
    });
    picked
}

fn tile(ui: &mut egui::Ui, theme: &Theme, level: Level, word_count: usize) -> bool {
    let enabled = word_count > 0;
    let size = egui::vec2(TILE_WIDTH, 100.0);
    let blurb = if enabled {
        level.blurb().to_owned()
    } else {
        "No words yet.".to_owned()
    };
    let label = format!("{}\n{blurb}", level.code());

    let mut clicked = false;
    ui.add_enabled_ui(enabled, |ui| {
        let button = egui::Button::new(
            egui::RichText::new(label)
                .font(theme.font_id(TypeStep::Heading))
                .color(theme.color32(ColorRole::TextPrimary)),
        )
        .corner_radius(egui::CornerRadius::same(theme.radius32(Radius::Lg)))
        .wrap();
        // `min_size` alone lets the button grow past it to fit long labels (e.g. "Upper
        // intermediate"); `add_sized` confines it to an exact rect instead, forcing the text to
        // wrap within `size` so every tile stays the same width.
        if ui.add_sized(size, button).clicked() {
            clicked = true;
        }
    });
    clicked
}
