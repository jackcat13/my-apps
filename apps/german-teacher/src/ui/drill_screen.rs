//! The Drill screen: a centered prompt/answer card, tinted green or red once judged, plus an
//! always-visible "Stop" button.

use design_system::egui::EguiTheme;
use design_system::{ColorRole, Radius, SpacingStep, Theme, TypeStep};
use eframe::egui;
use rand::Rng;

use crate::drill::{Answer, Direction, Drill, Mastery, Outcome, split_alternatives};
use crate::vocab::{Level, VocabularyEntry};

/// The Drill screen's state: the active [`Drill`], the level it's drawing from, the in-progress
/// answer text, and the last [`Outcome`] once the learner has submitted.
pub struct DrillScreen {
    level: Level,
    drill: Drill,
    answer: String,
    outcome: Option<Outcome>,
    /// Set whenever a new prompt is shown (on start and after "Next"), consumed by the next
    /// `card` call to focus the answer field without an extra click.
    focus_answer_field: bool,
}

impl DrillScreen {
    /// Starts a drill over `eligible`. Returns `None` if `eligible` is empty — the level picker
    /// must gate against that before offering a level.
    pub fn start(
        level: Level,
        eligible: &[&VocabularyEntry],
        mastery: &Mastery,
        rng: &mut impl Rng,
    ) -> Option<Self> {
        let drill = Drill::start(eligible, mastery, rng)?;
        Some(Self {
            level,
            drill,
            answer: String::new(),
            outcome: None,
            focus_answer_field: true,
        })
    }

    /// The level this drill is drawing words from.
    #[must_use]
    pub const fn level(&self) -> Level {
        self.level
    }

    /// Draws the screen. Returns `true` once "Stop" is pressed, signaling the caller to switch
    /// back to the level picker.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        entries: &[VocabularyEntry],
        eligible: &[&VocabularyEntry],
        mastery: &mut Mastery,
        rng: &mut impl Rng,
    ) -> bool {
        let Some(entry) = entries.get(self.drill.current().entry_id) else {
            return true;
        };

        ui.add_space(theme.points(SpacingStep::Xl));
        ui.vertical_centered(|ui| {
            self.card(ui, theme, entry, mastery, eligible, rng);
        });

        let mut stop = false;
        ui.add_space(theme.points(SpacingStep::Xl));
        ui.vertical_centered(|ui| {
            if ui.button("Stop").clicked() {
                stop = true;
            }
        });
        stop
    }

    fn card(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        entry: &VocabularyEntry,
        mastery: &mut Mastery,
        eligible: &[&VocabularyEntry],
        rng: &mut impl Rng,
    ) {
        let direction = self.drill.current().direction;
        let fill = match &self.outcome {
            None => theme.color32(ColorRole::Surface),
            Some(outcome) if outcome.correct => theme.color32(ColorRole::Success),
            Some(_) => theme.color32(ColorRole::Danger),
        };

        egui::Frame::new()
            .fill(fill)
            .corner_radius(egui::CornerRadius::same(theme.radius32(Radius::Lg)))
            .inner_margin(theme.points(SpacingStep::Lg))
            .show(ui, |ui| {
                ui.set_min_width(360.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new(direction.label())
                            .font(theme.font_id(TypeStep::Body))
                            .color(theme.color32(ColorRole::TextMuted)),
                    );
                    ui.add_space(theme.points(SpacingStep::Sm));
                    ui.label(
                        egui::RichText::new(prompt_text(entry, direction))
                            .font(theme.font_id(TypeStep::Title))
                            .color(theme.color32(ColorRole::TextPrimary)),
                    );
                    ui.add_space(theme.points(SpacingStep::Md));

                    let response = ui.add(
                        egui::TextEdit::singleline(&mut self.answer).hint_text("Type your answer"),
                    );
                    if self.focus_answer_field {
                        response.request_focus();
                        self.focus_answer_field = false;
                    }
                    let enter_pressed = response.lost_focus()
                        && ui.input(|input| input.key_pressed(egui::Key::Enter));
                    // Once an `Outcome` is shown, Enter and the answer field no longer matter for
                    // advancing, so the right arrow is free to mean "Next" too, without having to
                    // tab away from the (now read-only, in effect) answer field first.
                    let right_arrow_pressed = self.outcome.is_some()
                        && ui.input(|input| input.key_pressed(egui::Key::ArrowRight));

                    if let Some(outcome) = &self.outcome {
                        ui.add_space(theme.points(SpacingStep::Sm));
                        let verdict = if outcome.correct {
                            "Correct!"
                        } else {
                            "Not quite."
                        };
                        ui.label(
                            egui::RichText::new(verdict)
                                .font(theme.font_id(TypeStep::Heading))
                                .color(theme.color32(ColorRole::TextPrimary)),
                        );
                        ui.label(
                            egui::RichText::new(format!(
                                "Accepted: {}",
                                outcome.accepted.join(", ")
                            ))
                            .font(theme.font_id(TypeStep::Body))
                            .color(theme.color32(ColorRole::TextPrimary)),
                        );
                    }

                    ui.add_space(theme.points(SpacingStep::Md));
                    let next_clicked = if self.outcome.is_some() {
                        ui.add_sized([280.0, 36.0], egui::Button::new("Next ▸"))
                            .clicked()
                    } else {
                        let submit_clicked = ui
                            .add_sized([280.0, 36.0], egui::Button::new("Submit"))
                            .clicked();
                        submit_clicked || enter_pressed
                    };

                    if self.outcome.is_none() && next_clicked {
                        self.outcome = Some(self.drill.judge(
                            entry,
                            &Answer(self.answer.clone()),
                            mastery,
                        ));
                    } else if self.outcome.is_some()
                        && (next_clicked || enter_pressed || right_arrow_pressed)
                    {
                        self.answer.clear();
                        self.outcome = None;
                        self.focus_answer_field = true;
                        self.drill.advance(eligible, mastery, rng);
                    }
                });
            });
    }
}

fn prompt_text(entry: &VocabularyEntry, direction: Direction) -> String {
    match direction {
        Direction::DeToEn => entry.german_with_article(),
        // `translations` entries often pack several valid answers into one comma-joined gloss
        // (e.g. "then, after that"); show only the first alternative as the prompt rather than
        // the whole gloss.
        Direction::EnToDe => entry
            .translations
            .first()
            .map(|t| split_alternatives(t))
            .and_then(|alts| alts.into_iter().next())
            .unwrap_or_default(),
    }
}
