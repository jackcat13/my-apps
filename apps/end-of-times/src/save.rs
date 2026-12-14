//! Persists Dark essence between runs: the only piece of state this slice carries across
//! process restarts (`apps/end-of-times/docs/design.md`'s "What carries over between runs?").
//!
//! Saved as RON rather than this repo's usual `serde_json`/`toml` (see `docs/stacks/game.md`,
//! "Persistence"): a game save is hand-inspected and edited during development far more often
//! than an app's config file is, and RON's readability is worth the one extra dependency for
//! that specific use case.

use std::path::PathBuf;

use etcetera::{AppStrategy, AppStrategyArgs, HomeDirError, choose_app_strategy};
use serde::{Deserialize, Serialize};
use thiserror::Error;

const SAVE_FILE_NAME: &str = "save.ron";

/// Everything that persists between runs.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveData {
    /// Total Dark essence banked from every run so far.
    pub dark_essence: u32,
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

fn save_path() -> Result<PathBuf, SaveError> {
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
pub fn load() -> Result<SaveData, SaveError> {
    let path = save_path()?;
    if !path.exists() {
        return Ok(SaveData::default());
    }
    let contents = std::fs::read_to_string(&path).map_err(|source| SaveError::Io {
        path: path.clone(),
        source,
    })?;
    ron::from_str(&contents).map_err(|source| SaveError::Decode {
        path,
        source: Box::new(source),
    })
}

/// Writes the save data to disk, overwriting whatever was there.
pub fn save(data: SaveData) -> Result<(), SaveError> {
    let path = save_path()?;
    let contents = ron::ser::to_string_pretty(&data, ron::ser::PrettyConfig::default())
        .map_err(SaveError::Encode)?;
    std::fs::write(&path, contents).map_err(|source| SaveError::Io { path, source })
}

#[cfg(test)]
mod tests {
    use super::SaveData;

    #[test]
    fn round_trips_through_ron() {
        let data = SaveData { dark_essence: 42 };

        let encoded = ron::ser::to_string(&data).expect("serializing a plain struct cannot fail");
        let decoded: SaveData =
            ron::from_str(&encoded).expect("decoding what was just encoded cannot fail");

        assert_eq!(decoded, data);
    }
}
