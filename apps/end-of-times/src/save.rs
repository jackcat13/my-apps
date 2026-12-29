//! Persists what carries over between runs, Dark essence and the skills bought with it (`apps/end-of-times/docs/design.md`'s "What carries over between runs?").
//!
//! Saved as RON rather than this repo's usual `serde_json`/`toml` (see `docs/stacks/game.md`,
//! "Persistence"): a game save is hand-inspected and edited during development far more often
//! than an app's config file is, and RON's readability is worth the one extra dependency for
//! that specific use case.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use etcetera::{AppStrategy, AppStrategyArgs, HomeDirError, choose_app_strategy};
use serde::{Deserialize, Serialize};
use thiserror::Error;

const SAVE_FILE_NAME: &str = "save.ron";

/// Everything that persists between runs.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveData {
    /// Total Dark essence banked from every run so far.
    pub dark_essence: u32,
    /// Rank bought of each skill, by the skill's id in `assets/skill_tree.json`. Saves from
    /// before the skill tree existed have none.
    #[serde(default)]
    pub skills: BTreeMap<String, u32>,
}

/// Something went wrong resolving, reading, or writing the save file.
#[derive(Debug, Error)]
pub enum SaveError {
    #[error("could not resolve the OS data directory")]
    DataDir(#[source] HomeDirError),
    #[error("failed to access {path}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to parse save file {path}")]
    Decode {
        path: PathBuf,
        #[source]
        source: Box<ron::error::SpannedError>,
    },
    #[error("failed to encode save data")]
    Encode(#[source] ron::Error),
}

/// Where the save file lives, creating its folder if this is the first launch.
pub fn path() -> Result<PathBuf, SaveError> {
    let strategy = choose_app_strategy(AppStrategyArgs {
        top_level_domain: "dev".to_owned(),
        author: "jackcat13".to_owned(),
        app_name: "end-of-times".to_owned(),
    })
    .map_err(SaveError::DataDir)?;
    let dir = strategy.data_dir();
    std::fs::create_dir_all(&dir).map_err(|source| SaveError::Io {
        path: dir.clone(),
        source,
    })?;
    Ok(dir.join(SAVE_FILE_NAME))
}

/// Loads the persisted save data, or the default (no Dark essence banked yet) if no save file
/// exists yet.
pub fn load(path: &Path) -> Result<SaveData, SaveError> {
    if !path.exists() {
        return Ok(SaveData::default());
    }
    let contents = std::fs::read_to_string(path).map_err(|source| SaveError::Io {
        path: path.to_owned(),
        source,
    })?;
    ron::from_str(&contents).map_err(|source| SaveError::Decode {
        path: path.to_owned(),
        source: Box::new(source),
    })
}

/// Writes the save data to disk, overwriting whatever was there.
pub fn save(data: &SaveData, path: &Path) -> Result<(), SaveError> {
    let contents = ron::ser::to_string_pretty(data, ron::ser::PrettyConfig::default())
        .map_err(SaveError::Encode)?;
    std::fs::write(path, contents).map_err(|source| SaveError::Io {
        path: path.to_owned(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{SaveData, load, save};

    proptest! {
        #[test]
        fn round_trips_through_ron(
            dark_essence in any::<u32>(),
            skills in proptest::collection::btree_map("[a-z0-9_]{1,24}", any::<u32>(), 0..8),
        ) {
            let data = SaveData { dark_essence, skills };

            let encoded = ron::ser::to_string(&data).expect("serializing a plain struct");
            let decoded: SaveData = ron::from_str(&encoded).expect("decoding what was encoded");

            prop_assert_eq!(decoded, data);
        }
    }

    #[test]
    fn a_save_from_before_the_skill_tree_still_loads() {
        let decoded: SaveData = ron::from_str("(dark_essence: 42)").expect("an old save");

        assert_eq!(decoded.dark_essence, 42);
        assert!(decoded.skills.is_empty());
    }

    #[test]
    fn what_is_saved_to_a_file_is_what_loads_from_it() {
        let path = std::env::temp_dir().join(format!("eot-save-{}.ron", std::process::id()));
        let mut data = SaveData {
            dark_essence: 7,
            ..SaveData::default()
        };
        data.skills.insert("unlock_barracks".to_owned(), 1);

        save(&data, &path).expect("the temp folder is writable");
        let loaded = load(&path);
        std::fs::remove_file(&path).expect("the file was just written");

        assert_eq!(loaded.expect("a save just written"), data);
        assert_eq!(
            load(&path).expect("a missing file is a fresh start"),
            SaveData::default()
        );
    }
}
