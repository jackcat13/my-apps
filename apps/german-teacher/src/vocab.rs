//! Vocabulary data: CEFR levels, noun gender, and the entries loaded from the embedded dataset.

use serde::Deserialize;

const VOCABULARY_JSON: &str = include_str!("data/vocabulary.json");

/// A CEFR proficiency level, from beginner (A1) to mastery (C2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
pub enum Level {
    /// Beginner.
    A1,
    /// Elementary.
    A2,
    /// Intermediate.
    B1,
    /// Upper intermediate.
    B2,
    /// Advanced.
    C1,
    /// Mastery.
    C2,
}

impl Level {
    /// All levels, in ascending order — the order the level picker shows them in.
    pub const ALL: [Self; 6] = [Self::A1, Self::A2, Self::B1, Self::B2, Self::C1, Self::C2];

    /// The level's short CEFR code, e.g. `"A1"`.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::A1 => "A1",
            Self::A2 => "A2",
            Self::B1 => "B1",
            Self::B2 => "B2",
            Self::C1 => "C1",
            Self::C2 => "C2",
        }
    }

    /// A short, human-readable blurb for the level picker tile.
    #[must_use]
    pub const fn blurb(self) -> &'static str {
        match self {
            Self::A1 => "Beginner",
            Self::A2 => "Elementary",
            Self::B1 => "Intermediate",
            Self::B2 => "Upper intermediate",
            Self::C1 => "Advanced",
            Self::C2 => "Mastery",
        }
    }
}

/// The grammatical gender of a German noun, carried by its definite article.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
pub enum Gender {
    /// Masculine (`der`).
    Der,
    /// Feminine (`die`).
    Die,
    /// Neuter (`das`).
    Das,
}

impl Gender {
    /// The lowercase definite article, as it appears before the noun.
    #[must_use]
    pub const fn article(self) -> &'static str {
        match self {
            Self::Der => "der",
            Self::Die => "die",
            Self::Das => "das",
        }
    }
}

/// One vocabulary word: a fixed German headword plus its acceptable English translations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VocabularyEntry {
    /// Synthetic identifier, assigned at load time.
    pub id: usize,
    /// The German headword, shown regardless of [`crate::drill::Direction`].
    pub german: String,
    /// Acceptable English translations.
    pub translations: Vec<String>,
    /// The CEFR level this word belongs to.
    pub level: Level,
    /// The noun's gender, when the source tagged one. `None` for non-nouns and source gaps.
    pub gender: Option<Gender>,
}

impl VocabularyEntry {
    /// The headword prefixed with its definite article when [`Self::gender`] is known, e.g.
    /// `"das Haus"`; just [`Self::german`] otherwise. The form expected as a learner's answer
    /// in [`crate::drill::Direction::EnToDe`], and shown as the prompt in
    /// [`crate::drill::Direction::DeToEn`].
    #[must_use]
    pub fn german_with_article(&self) -> String {
        match self.gender {
            Some(gender) => format!("{} {}", gender.article(), self.german),
            None => self.german.clone(),
        }
    }
}

#[derive(Deserialize)]
struct RawEntry {
    german: String,
    translations: Vec<String>,
    level: Level,
    #[expect(
        dead_code,
        reason = "carried by the dataset, unused this map (issue #22)"
    )]
    part_of_speech: Option<String>,
    gender: Option<Gender>,
}

/// Loads and parses the vocabulary embedded in the binary, assigning each entry a synthetic id
/// in file order. Only fails if the embedded dataset itself is malformed, which this crate's
/// own tests guard against.
pub fn load() -> Result<Vec<VocabularyEntry>, serde_json::Error> {
    parse(VOCABULARY_JSON)
}

fn parse(json: &str) -> Result<Vec<VocabularyEntry>, serde_json::Error> {
    let raw: Vec<RawEntry> = serde_json::from_str(json)?;
    Ok(raw
        .into_iter()
        .enumerate()
        .map(|(id, entry)| VocabularyEntry {
            id,
            german: entry.german,
            translations: entry.translations,
            level: entry.level,
            gender: entry.gender,
        })
        .collect())
}

/// Returns the subset of `entries` belonging to `level`.
#[must_use]
pub fn for_level(entries: &[VocabularyEntry], level: Level) -> Vec<&VocabularyEntry> {
    entries
        .iter()
        .filter(|entry| entry.level == level)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Level, parse};

    #[test]
    fn embedded_dataset_parses() {
        let entries = super::load().expect("embedded dataset should parse");
        assert_ne!(entries.len(), 0);
    }

    #[test]
    fn ids_are_assigned_in_file_order_starting_at_zero() {
        let entries = super::load().expect("embedded dataset should parse");
        for (index, entry) in entries.iter().enumerate() {
            assert_eq!(entry.id, index);
        }
    }

    #[test]
    fn every_level_has_at_least_one_entry() {
        let entries = super::load().expect("embedded dataset should parse");
        for level in Level::ALL {
            assert_ne!(
                super::for_level(&entries, level).len(),
                0,
                "{} has no entries",
                level.code()
            );
        }
    }

    #[test]
    fn rejects_malformed_json() {
        assert!(parse("not json").is_err());
    }

    #[test]
    fn parses_an_entry_without_gender() {
        let json = r#"[{"german":"laufen","translations":["to run"],"level":"A1","part_of_speech":"verb","gender":null}]"#;
        let entries = parse(json).expect("valid minimal entry");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].gender, None);
    }

    #[test]
    fn german_with_article_prefixes_the_article_when_gender_is_known() {
        let json = r#"[{"german":"Haus","translations":["house"],"level":"A1","part_of_speech":"noun","gender":"Das"}]"#;
        let entries = parse(json).expect("valid minimal entry");
        assert_eq!(entries[0].german_with_article(), "das Haus");
    }

    #[test]
    fn german_with_article_is_just_the_headword_when_gender_is_unknown() {
        let json = r#"[{"german":"laufen","translations":["to run"],"level":"A1","part_of_speech":"verb","gender":null}]"#;
        let entries = parse(json).expect("valid minimal entry");
        assert_eq!(entries[0].german_with_article(), "laufen");
    }
}
