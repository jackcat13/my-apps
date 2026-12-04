//! Pure drill-loop logic: prompt selection, answer judging, and the session's Mastery map.
//! Kept free of `eframe`/`egui` so it can be unit-tested without a display.

use std::collections::HashMap;

use rand::seq::IndexedRandom;
use rand::{Rng, RngExt};

use crate::vocab::VocabularyEntry;

/// Which side of a [`VocabularyEntry`] is shown as the prompt, and which is judged as the
/// answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// German is shown; the answer is judged against `translations`.
    DeToEn,
    /// An English translation is shown; the answer is judged against `german`.
    EnToDe,
}

impl Direction {
    /// A short "from → to" label for display, e.g. on the Drill screen's card.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::DeToEn => "German \u{2192} English",
            Self::EnToDe => "English \u{2192} German",
        }
    }
}

/// A word drawn for the learner to translate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Prompt {
    /// The drawn word's id.
    pub entry_id: usize,
    /// Which side is shown vs. judged.
    pub direction: Direction,
}

/// The learner's raw, trimmed input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer(pub String);

/// The result of judging an [`Answer`] against a [`Prompt`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    /// Whether the answer was accepted.
    pub correct: bool,
    /// Every acceptable answer for this `Prompt`'s `Direction`, shown regardless of `correct`.
    pub accepted: Vec<String>,
}

/// One entry's running performance: how often it has been missed, and when it was last shown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct MasteryInfo {
    times_wrong: u32,
    last_seen_tick: usize,
}

/// Session-only performance tracking, one [`MasteryInfo`] per [`VocabularyEntry`] id. Created
/// once at app startup; survives a [`Drill`] being stopped and restarted, but not an app
/// restart.
#[derive(Debug, Clone, Default)]
pub struct Mastery {
    by_entry: HashMap<usize, MasteryInfo>,
}

impl Mastery {
    /// Records a drawn `entry_id` as shown at `tick`, and as wrong when `correct` is `false`.
    pub fn record(&mut self, entry_id: usize, tick: usize, correct: bool) {
        let info = self.by_entry.entry(entry_id).or_default();
        info.last_seen_tick = tick;
        if !correct {
            info.times_wrong = info.times_wrong.saturating_add(1);
        }
    }

    fn times_wrong(&self, entry_id: usize) -> u32 {
        self.by_entry
            .get(&entry_id)
            .map_or(0, |info| info.times_wrong)
    }
}

/// An active drill over one CEFR level's eligible words.
#[derive(Debug)]
pub struct Drill {
    /// Monotonic count of prompts shown so far this drill, not wall-clock time.
    pub tick: usize,
    current: Prompt,
    last_shown: usize,
}

impl Drill {
    /// Starts a new drill, drawing the first [`Prompt`] from `eligible`.
    ///
    /// Returns `None` if `eligible` is empty — callers must gate level selection so the Drill
    /// screen can assume a non-empty eligible set on every entry.
    pub fn start(
        eligible: &[&VocabularyEntry],
        mastery: &Mastery,
        rng: &mut impl Rng,
    ) -> Option<Self> {
        let first = draw(eligible, mastery, None, rng)?;
        let tick = 0;
        Some(Self {
            tick,
            last_shown: first.entry_id,
            current: first,
        })
    }

    /// The prompt currently shown.
    #[must_use]
    pub const fn current(&self) -> Prompt {
        self.current
    }

    /// Judges `answer` against `entry` for the current prompt's direction, records the result
    /// in `mastery`, and returns the [`Outcome`]. Does not advance the prompt — call
    /// [`Drill::advance`] once the learner acts on "Next".
    pub fn judge(
        &self,
        entry: &VocabularyEntry,
        answer: &Answer,
        mastery: &mut Mastery,
    ) -> Outcome {
        let outcome = judge(entry, self.current.direction, answer);
        mastery.record(entry.id, self.tick, outcome.correct);
        outcome
    }

    /// Draws the next [`Prompt`] from `eligible`, advancing `tick`.
    ///
    /// Returns `false` (leaving the current prompt and tick untouched) if `eligible` is empty;
    /// this cannot happen in practice since levels are gated non-empty at the picker, but keeps
    /// this type total rather than panicking.
    pub fn advance(
        &mut self,
        eligible: &[&VocabularyEntry],
        mastery: &Mastery,
        rng: &mut impl Rng,
    ) -> bool {
        let exclude = if eligible.len() > 1 {
            Some(self.last_shown)
        } else {
            None
        };
        let Some(next) = draw(eligible, mastery, exclude, rng) else {
            return false;
        };
        self.tick = self.tick.saturating_add(1);
        self.last_shown = next.entry_id;
        self.current = next;
        true
    }
}

/// Draws a weighted-random [`Prompt`] from `eligible`, excluding `exclude` when given. Weight
/// is `1 + times_wrong` per entry; `Direction` is chosen uniformly at random.
fn draw(
    eligible: &[&VocabularyEntry],
    mastery: &Mastery,
    exclude: Option<usize>,
    rng: &mut impl Rng,
) -> Option<Prompt> {
    let candidates: Vec<&&VocabularyEntry> = eligible
        .iter()
        .filter(|entry| Some(entry.id) != exclude)
        .collect();
    let pool = if candidates.is_empty() {
        eligible.iter().collect()
    } else {
        candidates
    };
    let weights: Vec<u32> = pool
        .iter()
        .map(|entry| 1 + mastery.times_wrong(entry.id))
        .collect();
    let entry = weighted_choice(&pool, &weights, rng)?;
    let direction = if rng.random_bool(0.5) {
        Direction::DeToEn
    } else {
        Direction::EnToDe
    };
    Some(Prompt {
        entry_id: entry.id,
        direction,
    })
}

fn weighted_choice<'a>(
    pool: &[&&'a VocabularyEntry],
    weights: &[u32],
    rng: &mut impl Rng,
) -> Option<&'a VocabularyEntry> {
    if pool.is_empty() {
        return None;
    }
    let indices: Vec<usize> = (0..pool.len()).collect();
    let chosen = indices
        .choose_weighted(rng, |&index| f64::from(weights[index]))
        .ok()?;
    Some(pool[*chosen])
}

/// Normalizes umlauts (`ä`→`ae`, `ö`→`oe`, `ü`→`ue`, `ß`→`ss`) and lowercases, for
/// umlaut-insensitive, case-insensitive comparison.
fn normalize(text: &str) -> String {
    text.to_lowercase()
        .replace('ä', "ae")
        .replace('ö', "oe")
        .replace('ü', "ue")
        .replace('ß', "ss")
}

/// Splits a translation gloss into its individually acceptable alternatives on top-level commas
/// or semicolons (e.g. `"then, after that"` → `["then", "after that"]`, `"to shine; to gleam"` →
/// `["to shine", "to gleam"]`), ignoring either nested inside parentheses (e.g.
/// `"motorway (Britain, Ireland, New Zealand), freeway"` keeps the parenthesized list intact as
/// one alternative). Many entries in `vocabulary.json` pack several valid answers into one
/// comma- or semicolon-joined string rather than separate `translations` entries; without this
/// split, typing any one of them alone was judged wrong because it was compared against the
/// whole gloss.
pub(crate) fn split_alternatives(text: &str) -> Vec<String> {
    let mut alternatives = Vec::new();
    let mut current = String::new();
    let mut depth = 0i32;
    for c in text.chars() {
        match c {
            '(' => {
                depth += 1;
                current.push(c);
            }
            ')' => {
                depth -= 1;
                current.push(c);
            }
            ',' | ';' if depth == 0 => {
                alternatives.push(current.trim().to_owned());
                current.clear();
            }
            _ => current.push(c),
        }
    }
    alternatives.push(current.trim().to_owned());
    alternatives.retain(|alt| !alt.is_empty());
    alternatives
}

/// Removes top-level parenthesized asides from `text` (e.g. `"training (exercise, chiefly
/// physical)"` → `"training"`), collapsing the surrounding whitespace. Nested parens are removed
/// along with their enclosing one. Returns `None` if `text` has no top-level parentheses, or if
/// stripping them would leave nothing.
fn strip_parenthetical(text: &str) -> Option<String> {
    let mut result = String::new();
    let mut depth = 0i32;
    let mut stripped_any = false;
    for c in text.chars() {
        match c {
            '(' => {
                depth += 1;
                stripped_any = true;
            }
            ')' => depth -= 1,
            _ if depth == 0 => result.push(c),
            _ => {}
        }
    }
    let collapsed = result.split_whitespace().collect::<Vec<_>>().join(" ");
    (stripped_any && !collapsed.is_empty()).then_some(collapsed)
}

fn judge(entry: &VocabularyEntry, direction: Direction, answer: &Answer) -> Outcome {
    let trimmed = answer.0.trim();
    match direction {
        Direction::DeToEn => {
            let alternatives: Vec<String> = entry
                .translations
                .iter()
                .flat_map(|t| split_alternatives(t))
                .flat_map(|alt| {
                    // Many glosses attach a clarifying aside to an otherwise-complete answer
                    // (e.g. "training (exercise, chiefly physical)"); accept the bare form too,
                    // since that's what a learner actually types.
                    let variant = strip_parenthetical(&alt);
                    std::iter::once(alt).chain(variant)
                })
                .collect();
            let normalized = normalize(trimmed);
            let correct = alternatives.iter().any(|alt| normalize(alt) == normalized);
            Outcome {
                correct,
                accepted: alternatives,
            }
        }
        Direction::EnToDe => {
            let expected = entry.german_with_article();
            let correct = normalize(trimmed) == normalize(&expected);
            Outcome {
                correct,
                accepted: vec![expected],
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::{Answer, Direction, Drill, Mastery, judge};
    use crate::vocab::{Gender, Level, VocabularyEntry};

    fn entry(
        id: usize,
        german: &str,
        translations: &[&str],
        gender: Option<Gender>,
    ) -> VocabularyEntry {
        VocabularyEntry {
            id,
            german: german.to_owned(),
            translations: translations.iter().map(|t| (*t).to_owned()).collect(),
            level: Level::A1,
            gender,
        }
    }

    #[test]
    fn de_to_en_accepts_any_listed_translation_case_insensitively() {
        let e = entry(0, "Haus", &["house", "building"], None);
        let outcome = judge(&e, Direction::DeToEn, &Answer("  BUILDING  ".to_owned()));
        assert!(outcome.correct);
    }

    #[test]
    fn de_to_en_rejects_unlisted_translation() {
        let e = entry(0, "Haus", &["house"], None);
        let outcome = judge(&e, Direction::DeToEn, &Answer("home".to_owned()));
        assert!(!outcome.correct);
    }

    #[test]
    fn en_to_de_requires_correct_article_when_gender_known() {
        let e = entry(0, "Haus", &["house"], Some(Gender::Das));
        assert!(judge(&e, Direction::EnToDe, &Answer("das Haus".to_owned())).correct);
        assert!(!judge(&e, Direction::EnToDe, &Answer("Haus".to_owned())).correct);
        assert!(!judge(&e, Direction::EnToDe, &Answer("der Haus".to_owned())).correct);
    }

    #[test]
    fn en_to_de_skips_article_validation_when_gender_unknown() {
        let e = entry(0, "laufen", &["to run"], None);
        assert!(judge(&e, Direction::EnToDe, &Answer("laufen".to_owned())).correct);
    }

    #[test]
    fn en_to_de_judging_is_umlaut_and_case_insensitive() {
        let e = entry(0, "Übung", &["exercise"], Some(Gender::Die));
        assert!(judge(&e, Direction::EnToDe, &Answer("DIE UEBUNG".to_owned())).correct);
    }

    #[test]
    fn de_to_en_judging_is_umlaut_insensitive() {
        let e = entry(0, "schön", &["beautiful", "schoen"], None);
        assert!(judge(&e, Direction::DeToEn, &Answer("beautiful".to_owned())).correct);
    }

    #[test]
    fn ss_and_eszett_are_interchangeable() {
        let e = entry(0, "Straße", &["street"], Some(Gender::Die));
        assert!(judge(&e, Direction::EnToDe, &Answer("die Strasse".to_owned())).correct);
    }

    #[test]
    fn de_to_en_accepts_one_alternative_from_a_comma_joined_gloss() {
        let e = entry(0, "dann", &["then, after that", "then, in that case"], None);
        assert!(judge(&e, Direction::DeToEn, &Answer("then".to_owned())).correct);
        assert!(judge(&e, Direction::DeToEn, &Answer("after that".to_owned())).correct);
        assert!(judge(&e, Direction::DeToEn, &Answer("in that case".to_owned())).correct);
        let outcome = judge(&e, Direction::DeToEn, &Answer("then".to_owned()));
        assert_eq!(
            outcome.accepted,
            vec![
                "then".to_owned(),
                "after that".to_owned(),
                "then".to_owned(),
                "in that case".to_owned(),
            ]
        );
    }

    #[test]
    fn de_to_en_accepts_one_alternative_from_a_semicolon_joined_gloss() {
        let e = entry(
            0,
            "scheinen",
            &["to shine; to gleam", "to seem; to appear"],
            None,
        );
        assert!(judge(&e, Direction::DeToEn, &Answer("to shine".to_owned())).correct);
        assert!(judge(&e, Direction::DeToEn, &Answer("to gleam".to_owned())).correct);
        assert!(judge(&e, Direction::DeToEn, &Answer("to seem".to_owned())).correct);
        assert!(judge(&e, Direction::DeToEn, &Answer("to appear".to_owned())).correct);
    }

    #[test]
    fn de_to_en_keeps_semicolons_nested_in_parentheses_as_one_alternative() {
        let e = entry(0, "gut", &["good (effective; useful)"], None);
        assert!(
            judge(
                &e,
                Direction::DeToEn,
                &Answer("good (effective; useful)".to_owned())
            )
            .correct
        );
        assert!(!judge(&e, Direction::DeToEn, &Answer("effective".to_owned())).correct);
    }

    #[test]
    fn de_to_en_keeps_commas_nested_in_parentheses_as_one_alternative() {
        let e = entry(
            0,
            "Autobahn",
            &["motorway (Britain, Ireland, New Zealand), freeway"],
            None,
        );
        assert!(judge(&e, Direction::DeToEn, &Answer("freeway".to_owned())).correct);
        assert!(
            judge(
                &e,
                Direction::DeToEn,
                &Answer("motorway (Britain, Ireland, New Zealand)".to_owned())
            )
            .correct
        );
    }

    #[test]
    fn de_to_en_accepts_the_bare_word_when_the_gloss_has_a_clarifying_aside() {
        let e = entry(
            0,
            "Training",
            &["training (exercise, chiefly physical)"],
            None,
        );
        assert!(judge(&e, Direction::DeToEn, &Answer("training".to_owned())).correct);
        assert!(
            judge(
                &e,
                Direction::DeToEn,
                &Answer("training (exercise, chiefly physical)".to_owned())
            )
            .correct
        );
    }

    #[test]
    fn outcome_always_lists_accepted_answers_even_when_wrong() {
        let e = entry(0, "Haus", &["house", "building"], None);
        let outcome = judge(&e, Direction::DeToEn, &Answer("wrong".to_owned()));
        assert!(!outcome.correct);
        assert_eq!(
            outcome.accepted,
            vec!["house".to_owned(), "building".to_owned()]
        );
    }

    #[test]
    fn single_eligible_word_may_repeat_immediately() {
        let e = entry(0, "Haus", &["house"], None);
        let eligible = vec![&e];
        let mut rng = StdRng::seed_from_u64(1);
        let mastery = Mastery::default();
        let mut drill =
            Drill::start(&eligible, &mastery, &mut rng).expect("non-empty eligible set");
        assert_eq!(drill.current().entry_id, 0);
        assert!(drill.advance(&eligible, &mastery, &mut rng));
        assert_eq!(drill.current().entry_id, 0);
    }

    #[test]
    fn two_eligible_words_never_repeat_the_last_shown() {
        let a = entry(0, "Haus", &["house"], None);
        let b = entry(1, "Baum", &["tree"], None);
        let eligible = vec![&a, &b];
        let mastery = Mastery::default();
        for seed in 0..20 {
            let mut rng = StdRng::seed_from_u64(seed);
            let mut drill =
                Drill::start(&eligible, &mastery, &mut rng).expect("non-empty eligible set");
            let first = drill.current().entry_id;
            assert!(drill.advance(&eligible, &mastery, &mut rng));
            assert_ne!(drill.current().entry_id, first);
        }
    }

    #[test]
    fn start_returns_none_for_an_empty_eligible_set() {
        let eligible: Vec<&VocabularyEntry> = Vec::new();
        let mastery = Mastery::default();
        let mut rng = StdRng::seed_from_u64(0);
        assert!(Drill::start(&eligible, &mastery, &mut rng).is_none());
    }

    #[test]
    fn advance_increments_tick() {
        let a = entry(0, "Haus", &["house"], None);
        let b = entry(1, "Baum", &["tree"], None);
        let eligible = vec![&a, &b];
        let mastery = Mastery::default();
        let mut rng = StdRng::seed_from_u64(7);
        let mut drill =
            Drill::start(&eligible, &mastery, &mut rng).expect("non-empty eligible set");
        assert_eq!(drill.tick, 0);
        assert!(drill.advance(&eligible, &mastery, &mut rng));
        assert_eq!(drill.tick, 1);
    }

    #[test]
    fn mastery_records_wrong_answers_and_last_seen_tick() {
        let e = entry(0, "Haus", &["house"], None);
        let mut mastery = Mastery::default();
        mastery.record(e.id, 3, false);
        assert_eq!(mastery.times_wrong(e.id), 1);
        mastery.record(e.id, 5, true);
        assert_eq!(mastery.times_wrong(e.id), 1);
        assert_eq!(
            mastery
                .by_entry
                .get(&e.id)
                .expect("recorded")
                .last_seen_tick,
            5
        );
    }
}
