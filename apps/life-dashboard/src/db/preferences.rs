//! Load/save for the singleton `preferences` row.

use sqlx::SqlitePool;

use super::DbError;

/// App-wide preferences, persisted across restarts.
#[derive(Debug, Clone, PartialEq)]
pub struct Preferences {
    /// ISO 4217 code totals are shown in.
    pub display_currency: String,
}

/// Loads the current preferences. The migration seeds the singleton row, so this never
/// needs to invent a default.
pub async fn load(pool: &SqlitePool) -> Result<Preferences, DbError> {
    let (display_currency,): (String,) =
        sqlx::query_as("SELECT display_currency FROM preferences WHERE id = 0")
            .fetch_one(pool)
            .await
            .map_err(DbError::Query)?;
    Ok(Preferences { display_currency })
}

/// Persists new preferences over the singleton row.
pub async fn save(pool: &SqlitePool, preferences: &Preferences) -> Result<(), DbError> {
    sqlx::query("UPDATE preferences SET display_currency = ? WHERE id = 0")
        .bind(&preferences.display_currency)
        .execute(pool)
        .await
        .map_err(DbError::Query)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Preferences, load, save};
    use crate::db::connect;

    #[tokio::test]
    async fn freshly_migrated_database_has_sensible_defaults() {
        let dir = tempfile::tempdir().expect("creating a temp dir cannot fail in CI");
        let pool = connect(&dir.path().join("db.sqlite3"))
            .await
            .expect("connect");

        let preferences = load(&pool).await.expect("load");

        assert_eq!(preferences.display_currency, "EUR");
    }

    #[tokio::test]
    async fn saved_preferences_round_trip() {
        let dir = tempfile::tempdir().expect("creating a temp dir cannot fail in CI");
        let pool = connect(&dir.path().join("db.sqlite3"))
            .await
            .expect("connect");
        let updated = Preferences {
            display_currency: "USD".to_owned(),
        };

        save(&pool, &updated).await.expect("save");

        assert_eq!(load(&pool).await.expect("load"), updated);
    }
}
