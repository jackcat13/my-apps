//! Top-level `eframe::App`: owns the vocabulary, the session-only Mastery map, and switches
//! between the level picker and the Drill screen.

use design_system::Theme;
use design_system::egui::EguiTheme;
use eframe::egui;
use rand::rngs::ThreadRng;

use crate::drill::Mastery;
use crate::ui::{DrillScreen, PickerAction, VocabListScreen, level_picker_ui};
use crate::vocab::VocabularyEntry;

enum Screen {
    LevelPicker,
    Drilling(DrillScreen),
    VocabList(VocabListScreen),
}

/// The `eframe::App` implementation: level picker on startup, switching to a Drill screen once
/// a level is picked, and back again on "Stop".
pub struct App {
    entries: Vec<VocabularyEntry>,
    mastery: Mastery,
    screen: Screen,
    rng: ThreadRng,
}

impl App {
    /// Builds the app with the given vocabulary, starting on the level picker.
    #[must_use]
    pub fn new(entries: Vec<VocabularyEntry>) -> Self {
        Self {
            entries,
            mastery: Mastery::default(),
            screen: Screen::LevelPicker,
            rng: rand::rng(),
        }
    }
}

impl std::fmt::Debug for App {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("App").finish_non_exhaustive()
    }
}

impl eframe::App for App {
    fn logic(&mut self, _ctx: &egui::Context, _frame: &mut eframe::Frame) {}

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let theme = Theme::signal_dark();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme.color32(design_system::ColorRole::Background)))
            .show(ui, |ui| match &mut self.screen {
                Screen::LevelPicker => match level_picker_ui(ui, &theme, &self.entries) {
                    Some(PickerAction::Start(level)) => {
                        let eligible = crate::vocab::for_level(&self.entries, level);
                        if let Some(drill) =
                            DrillScreen::start(level, &eligible, &self.mastery, &mut self.rng)
                        {
                            self.screen = Screen::Drilling(drill);
                        }
                    }
                    Some(PickerAction::ViewAll) => {
                        self.screen = Screen::VocabList(VocabListScreen::new(&self.entries));
                    }
                    None => {}
                },
                Screen::Drilling(drill) => {
                    let eligible = crate::vocab::for_level(&self.entries, drill.level());
                    if drill.ui(
                        ui,
                        &theme,
                        &self.entries,
                        &eligible,
                        &mut self.mastery,
                        &mut self.rng,
                    ) {
                        self.screen = Screen::LevelPicker;
                    }
                }
                Screen::VocabList(list) => {
                    if list.ui(ui, &theme, &self.entries) {
                        self.screen = Screen::LevelPicker;
                    }
                }
            });
    }
}
