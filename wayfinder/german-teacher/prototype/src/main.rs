//! THROWAWAY prototype for wayfinder ticket 05 ("Prototype level-picker + Drill screen
//! UI/behavior"). Not part of any real app, not registered in the root AGENTS.md registry.
//! Mechanics (types, judging, selection) are fixed by ticket 04 and NOT re-decided here — only
//! how the two screens look and behave is being explored, via three switchable variants.
//!
//! Run with: cargo run

use eframe::egui;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, PartialEq)]
enum Variant {
    AListInline,
    BGridCard,
    CMinimalFocus,
}

impl Variant {
    const ALL: [Variant; 3] = [
        Variant::AListInline,
        Variant::BGridCard,
        Variant::CMinimalFocus,
    ];

    fn label(self) -> &'static str {
        match self {
            Variant::AListInline => "A — List & Inline",
            Variant::BGridCard => "B — Grid & Card",
            Variant::CMinimalFocus => "C — Minimal Focus",
        }
    }

    fn next(self) -> Variant {
        let idx = Variant::ALL.iter().position(|v| *v == self).unwrap();
        Variant::ALL[(idx + 1) % Variant::ALL.len()]
    }

    fn prev(self) -> Variant {
        let idx = Variant::ALL.iter().position(|v| *v == self).unwrap();
        Variant::ALL[(idx + Variant::ALL.len() - 1) % Variant::ALL.len()]
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Level {
    A1,
    A2,
    B1,
    B2,
    C1,
    C2,
}

impl Level {
    const ALL: [Level; 6] = [
        Level::A1,
        Level::A2,
        Level::B1,
        Level::B2,
        Level::C1,
        Level::C2,
    ];

    fn label(self) -> &'static str {
        match self {
            Level::A1 => "A1",
            Level::A2 => "A2",
            Level::B1 => "B1",
            Level::B2 => "B2",
            Level::C1 => "C1",
            Level::C2 => "C2",
        }
    }

    fn blurb(self) -> &'static str {
        match self {
            Level::A1 => "Beginner",
            Level::A2 => "Elementary",
            Level::B1 => "Intermediate",
            Level::B2 => "Upper intermediate",
            Level::C1 => "Advanced",
            Level::C2 => "Mastery",
        }
    }
}

// Mirrors ticket 04's settled types exactly (not re-decided here).
#[derive(Clone, Copy, PartialEq)]
enum Direction {
    DeToEn,
    EnToDe,
}

#[derive(Clone, Copy, PartialEq)]
enum Gender {
    Der,
    Die,
    Das,
}

impl Gender {
    fn article(self) -> &'static str {
        match self {
            Gender::Der => "der",
            Gender::Die => "die",
            Gender::Das => "das",
        }
    }
}

#[derive(Clone)]
struct VocabularyEntry {
    id: usize,
    german: String,
    translations: Vec<String>,
    level: Level,
    gender: Option<Gender>,
}

struct Prompt {
    entry_id: usize,
    direction: Direction,
}

struct Outcome {
    correct: bool,
    accepted: Vec<String>,
}

fn mock_vocabulary() -> Vec<VocabularyEntry> {
    vec![
        VocabularyEntry {
            id: 0,
            german: "Haus".into(),
            translations: vec!["house".into()],
            level: Level::A1,
            gender: Some(Gender::Das),
        },
        VocabularyEntry {
            id: 1,
            german: "Katze".into(),
            translations: vec!["cat".into()],
            level: Level::A1,
            gender: Some(Gender::Die),
        },
        VocabularyEntry {
            id: 2,
            german: "laufen".into(),
            translations: vec!["to run".into(), "to walk".into()],
            level: Level::A1,
            gender: None,
        },
        VocabularyEntry {
            id: 3,
            german: "Tisch".into(),
            translations: vec!["table".into()],
            level: Level::A2,
            gender: Some(Gender::Der),
        },
        VocabularyEntry {
            id: 4,
            german: "schön".into(),
            translations: vec!["beautiful".into(), "nice".into()],
            level: Level::A2,
            gender: None,
        },
    ]
}

fn pseudo_random(n: usize) -> usize {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    (nanos as usize) % n.max(1)
}

fn accepted_answers(entry: &VocabularyEntry, direction: Direction) -> Vec<String> {
    match direction {
        Direction::DeToEn => entry.translations.clone(),
        Direction::EnToDe => match entry.gender {
            Some(g) => vec![format!("{} {}", g.article(), entry.german)],
            None => vec![entry.german.clone()],
        },
    }
}

fn judge(entry: &VocabularyEntry, direction: Direction, answer: &str) -> Outcome {
    let accepted = accepted_answers(entry, direction);
    let normalize = |s: &str| {
        s.trim()
            .to_lowercase()
            .replace("ä", "ae")
            .replace("ö", "oe")
            .replace("ü", "ue")
            .replace("ß", "ss")
    };
    let correct = accepted.iter().any(|a| normalize(a) == normalize(answer));
    Outcome { correct, accepted }
}

fn prompt_text(entry: &VocabularyEntry, direction: Direction) -> String {
    match direction {
        Direction::DeToEn => entry.german.clone(),
        Direction::EnToDe => entry.translations.first().cloned().unwrap_or_default(),
    }
}

struct App {
    variant: Variant,
    vocabulary: Vec<VocabularyEntry>,
    screen_is_drill: bool,
    level: Option<Level>,
    prompt: Option<Prompt>,
    last_entry_id: Option<usize>,
    tick: usize,
    answer: String,
    outcome: Option<Outcome>,
}

impl Default for App {
    fn default() -> Self {
        Self {
            variant: Variant::AListInline,
            vocabulary: mock_vocabulary(),
            screen_is_drill: false,
            level: None,
            prompt: None,
            last_entry_id: None,
            tick: 0,
            answer: String::new(),
            outcome: None,
        }
    }
}

impl App {
    fn start_drill(&mut self, level: Level) {
        self.level = Some(level);
        self.screen_is_drill = true;
        self.last_entry_id = None;
        self.tick = 0;
        self.draw_next_prompt();
    }

    fn stop_drill(&mut self) {
        self.screen_is_drill = false;
        self.level = None;
        self.prompt = None;
        self.outcome = None;
        self.answer.clear();
    }

    fn draw_next_prompt(&mut self) {
        let Some(level) = self.level else { return };
        let eligible: Vec<&VocabularyEntry> = self
            .vocabulary
            .iter()
            .filter(|e| e.level == level && Some(e.id) != self.last_entry_id)
            .collect();
        let eligible = if eligible.is_empty() {
            self.vocabulary
                .iter()
                .filter(|e| e.level == level)
                .collect()
        } else {
            eligible
        };
        if eligible.is_empty() {
            self.prompt = None;
            return;
        }
        let entry = eligible[pseudo_random(eligible.len())];
        let direction = if pseudo_random(2) == 0 {
            Direction::DeToEn
        } else {
            Direction::EnToDe
        };
        self.last_entry_id = Some(entry.id);
        self.tick += 1;
        self.prompt = Some(Prompt {
            entry_id: entry.id,
            direction,
        });
        self.outcome = None;
        self.answer.clear();
    }

    fn submit_answer(&mut self) {
        let Some(prompt) = &self.prompt else { return };
        let entry = self
            .vocabulary
            .iter()
            .find(|e| e.id == prompt.entry_id)
            .unwrap()
            .clone();
        self.outcome = Some(judge(&entry, prompt.direction, &self.answer));
    }

    fn variant_switcher(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let text_focused = ctx.memory(|m| m.focused().is_some());
        if !text_focused {
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                self.variant = self.variant.next();
            }
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                self.variant = self.variant.prev();
            }
        }
        egui::Panel::bottom("variant_switcher").show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.button("◀").clicked() {
                    self.variant = self.variant.prev();
                }
                ui.label(format!("Variant: {}", self.variant.label()));
                if ui.button("▶").clicked() {
                    self.variant = self.variant.next();
                }
                ui.label("  (arrow keys also cycle, when no text field is focused)");
            });
        });
    }

    fn level_picker(&mut self, ui: &mut egui::Ui) {
        match self.variant {
            Variant::AListInline => {
                ui.heading("Choose a level");
                for level in Level::ALL {
                    if ui
                        .button(format!("{} — {}", level.label(), level.blurb()))
                        .clicked()
                    {
                        self.start_drill(level);
                    }
                }
            }
            Variant::BGridCard => {
                ui.heading("Choose a level");
                egui::Grid::new("level_grid")
                    .spacing([12.0, 12.0])
                    .show(ui, |ui| {
                        for (i, level) in Level::ALL.iter().enumerate() {
                            let resp = ui.add_sized(
                                [120.0, 80.0],
                                egui::Button::new(format!("{}\n{}", level.label(), level.blurb())),
                            );
                            if resp.clicked() {
                                self.start_drill(*level);
                            }
                            if i % 2 == 1 {
                                ui.end_row();
                            }
                        }
                    });
            }
            Variant::CMinimalFocus => {
                ui.heading("Level");
                ui.horizontal(|ui| {
                    for level in Level::ALL {
                        let selected = self.level == Some(level);
                        if ui.selectable_label(selected, level.label()).clicked() {
                            self.level = Some(level);
                        }
                    }
                });
                ui.add_space(8.0);
                ui.add_enabled_ui(self.level.is_some(), |ui| {
                    if ui.button("Start ▸").clicked() {
                        if let Some(level) = self.level {
                            self.start_drill(level);
                        }
                    }
                });
            }
        }
    }

    fn drill_screen(&mut self, ui: &mut egui::Ui) {
        let Some(prompt) = &self.prompt else {
            ui.label("No eligible words for this level.");
            if ui.button("Back").clicked() {
                self.stop_drill();
            }
            return;
        };
        let entry = self
            .vocabulary
            .iter()
            .find(|e| e.id == prompt.entry_id)
            .unwrap()
            .clone();
        let direction = prompt.direction;
        let text = prompt_text(&entry, direction);

        match self.variant {
            Variant::AListInline => {
                ui.horizontal(|ui| {
                    ui.label(format!("Level: {}", self.level.unwrap().label()));
                    if ui.button("Stop").clicked() {
                        self.stop_drill();
                        return;
                    }
                });
                ui.separator();
                ui.heading(&text);
                ui.text_edit_singleline(&mut self.answer);
                if let Some(outcome) = &self.outcome {
                    ui.label(if outcome.correct {
                        "✅ Correct!"
                    } else {
                        "❌ Incorrect"
                    });
                    ui.label(format!("Accepted: {}", outcome.accepted.join(" / ")));
                    if ui.button("Next").clicked() {
                        self.draw_next_prompt();
                    }
                } else if ui.button("Submit").clicked() {
                    self.submit_answer();
                }
            }
            Variant::BGridCard => {
                ui.horizontal(|ui| {
                    if ui.small_button("Stop").clicked() {
                        self.stop_drill();
                        return;
                    }
                    ui.label(format!("Level {}", self.level.unwrap().label()));
                });
                let fill = match &self.outcome {
                    Some(o) if o.correct => egui::Color32::from_rgb(40, 80, 40),
                    Some(_) => egui::Color32::from_rgb(80, 40, 40),
                    None => ui.visuals().widgets.inactive.bg_fill,
                };
                egui::Frame::group(ui.style()).fill(fill).show(ui, |ui| {
                    ui.set_min_size(egui::vec2(260.0, 140.0));
                    ui.vertical_centered(|ui| {
                        ui.add_space(8.0);
                        ui.heading(&text);
                        ui.add_space(4.0);
                        ui.text_edit_singleline(&mut self.answer);
                        if let Some(outcome) = &self.outcome {
                            ui.label(if outcome.correct {
                                "Correct!"
                            } else {
                                "Incorrect"
                            });
                            ui.label(format!("Accepted: {}", outcome.accepted.join(" / ")));
                        } else if ui.button("Check").clicked() {
                            self.submit_answer();
                        }
                    });
                });
                if self.outcome.is_some() {
                    ui.add_space(8.0);
                    if ui
                        .add_sized([200.0, 32.0], egui::Button::new("Next ▸"))
                        .clicked()
                    {
                        self.draw_next_prompt();
                    }
                }
            }
            Variant::CMinimalFocus => {
                ui.horizontal(|ui| {
                    ui.add_space(ui.available_width() - 30.0);
                    if ui.label(egui::RichText::new("✕").weak()).clicked() {
                        self.stop_drill();
                        return;
                    }
                });
                ui.vertical_centered(|ui| {
                    ui.add_space(20.0);
                    ui.heading(egui::RichText::new(&text).size(32.0));
                    ui.add_space(12.0);
                    if let Some(outcome) = &self.outcome {
                        ui.label(if outcome.correct { "✓" } else { "✗" });
                        ui.label(format!("Accepted: {}", outcome.accepted.join(" / ")));
                        if ui.link("Next ▸").clicked() {
                            self.draw_next_prompt();
                        }
                    } else {
                        let resp = ui.text_edit_singleline(&mut self.answer);
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            self.submit_answer();
                        }
                    }
                });
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.variant_switcher(ui);
        egui::CentralPanel::default_margins().show(ui, |ui| {
            if self.screen_is_drill {
                self.drill_screen(ui);
            } else {
                self.level_picker(ui);
            }
        });
    }
}

fn main() -> eframe::Result<()> {
    eframe::run_native(
        "german-teacher UI prototype (THROWAWAY — ticket 05)",
        eframe::NativeOptions::default(),
        Box::new(|_cc| Ok(Box::new(App::default()))),
    )
}
