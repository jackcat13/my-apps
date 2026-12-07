//! The vocabulary list screen: every entry in ascending alphabetical order, with a search box
//! that filters by any translation (or the German headword itself).

use design_system::egui::EguiTheme;
use design_system::{ColorRole, Radius, SpacingStep, Theme, TypeStep};
use eframe::egui;

use crate::vocab::VocabularyEntry;

/// The vocabulary list screen's state: entry indices sorted once by German headword, and the
/// current search text.
pub struct VocabListScreen {
    /// Indices into the full entry list, ascending by [`VocabularyEntry::german`].
    sorted: Vec<usize>,
    search: String,
}

impl VocabListScreen {
    /// Builds the screen, sorting `entries` once by headword.
    #[must_use]
    pub fn new(entries: &[VocabularyEntry]) -> Self {
        let mut sorted: Vec<usize> = (0..entries.len()).collect();
        sorted.sort_by(|&a, &b| {
            entries[a]
                .german
                .to_lowercase()
                .cmp(&entries[b].german.to_lowercase())
        });
        Self {
            sorted,
            search: String::new(),
        }
    }

    /// Draws the screen. Returns `true` once "Back" is pressed, signaling the caller to switch
    /// back to the main menu.
    pub fn ui(&mut self, ui: &mut egui::Ui, theme: &Theme, entries: &[VocabularyEntry]) -> bool {
        let mut back = false;

        ui.add_space(theme.points(SpacingStep::Lg));
        ui.horizontal(|ui| {
            if ui.button("◂ Back").clicked() {
                back = true;
            }
            ui.add_space(theme.points(SpacingStep::Md));
            ui.label(
                egui::RichText::new("All vocabulary")
                    .font(theme.font_id(TypeStep::Title))
                    .color(theme.color32(ColorRole::Accent)),
            );
        });

        ui.add_space(theme.points(SpacingStep::Sm));
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("Search translation")
                    .font(theme.font_id(TypeStep::Body))
                    .color(theme.color32(ColorRole::TextMuted)),
            );
            ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("e.g. house, to run..."));
        });
        ui.add_space(theme.points(SpacingStep::Md));

        let query = self.search.trim().to_lowercase();
        let filtered: Vec<usize> = self
            .sorted
            .iter()
            .copied()
            .filter(|&id| entries.get(id).is_some_and(|entry| matches(entry, &query)))
            .collect();

        ui.label(
            egui::RichText::new(format!("{} word(s)", filtered.len()))
                .font(theme.font_id(TypeStep::Body))
                .color(theme.color32(ColorRole::TextMuted)),
        );
        ui.add_space(theme.points(SpacingStep::Sm));

        egui::ScrollArea::vertical().show(ui, |ui| {
            for id in filtered {
                let Some(entry) = entries.get(id) else {
                    continue;
                };
                row(ui, theme, entry);
            }
        });

        back
    }
}

/// Whether `entry` matches `query`: an empty query matches everything; otherwise the query must
/// be a substring of the German headword or of any translation, case-insensitively.
fn matches(entry: &VocabularyEntry, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    entry.german.to_lowercase().contains(query)
        || entry
            .translations
            .iter()
            .any(|translation| translation.to_lowercase().contains(query))
}

fn row(ui: &mut egui::Ui, theme: &Theme, entry: &VocabularyEntry) {
    egui::Frame::new()
        .fill(theme.color32(ColorRole::Surface))
        .corner_radius(egui::CornerRadius::same(theme.radius32(Radius::Sm)))
        .inner_margin(theme.points(SpacingStep::Sm))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(entry.german_with_article())
                        .font(theme.font_id(TypeStep::Heading))
                        .color(theme.color32(ColorRole::TextPrimary)),
                );
                ui.add_space(theme.points(SpacingStep::Md));
                ui.label(
                    egui::RichText::new(entry.translations.join(", "))
                        .font(theme.font_id(TypeStep::Body))
                        .color(theme.color32(ColorRole::TextPrimary)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(entry.level.code())
                            .font(theme.font_id(TypeStep::Body))
                            .color(theme.color32(ColorRole::TextMuted)),
                    );
                });
            });
        });
    ui.add_space(theme.points(SpacingStep::Xs));
}
