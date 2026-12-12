#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "startup stops with a clear message when the server cannot start"
)]

use sqlx::PgPool;
use sqlx::migrate::MigrateError;

pub async fn run(database_url: &str) {
    let db = PgPool::connect(database_url)
        .await
        .expect("could not connect to DATABASE_URL");
    apply(&db).await.expect("could not apply the migrations");
    tracing::info!("the database is up to date");
}

pub(crate) async fn apply(db: &PgPool) -> Result<(), MigrateError> {
    sqlx::migrate!().run(db).await
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn applied(db: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM _sqlx_migrations WHERE success")
            .fetch_one(db)
            .await
            .unwrap()
    }

    const UNINDEXED_FOREIGN_KEYS: &[(&str, &str, &str)] = &[(
        "account_events",
        "kind",
        "account_event_kinds is a small lookup table that only migrations change",
    )];

    async fn unindexed_foreign_keys(db: &PgPool) -> Vec<(String, String)> {
        sqlx::query!(
            r#"SELECT c.conrelid::regclass::text AS "table!", a.attname::text AS "column!"
               FROM pg_constraint c
               JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = c.conkey[1]
               WHERE c.contype = 'f' AND c.connamespace = 'public'::regnamespace
                 AND NOT EXISTS (
                     SELECT 1 FROM pg_index i
                     WHERE i.indrelid = c.conrelid AND i.indkey[0] = c.conkey[1]
                 )
               ORDER BY 1, 2"#
        )
        .fetch_all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|row| (row.table, row.column))
        .collect()
    }

    #[sqlx::test]
    async fn every_foreign_key_has_an_index_starting_with_its_column(db: PgPool) {
        let allowed: Vec<(String, String)> = UNINDEXED_FOREIGN_KEYS
            .iter()
            .map(|(table, column, _reason)| (table.to_string(), column.to_string()))
            .collect();

        assert_eq!(
            unindexed_foreign_keys(&db).await,
            allowed,
            "index each foreign key in a migration, or list it in UNINDEXED_FOREIGN_KEYS with its reason"
        );
    }

    #[sqlx::test(migrations = false)]
    async fn an_empty_database_is_brought_up_to_date_and_a_second_run_changes_nothing(db: PgPool) {
        apply(&db).await.unwrap();
        let after_first_run = applied(&db).await;
        apply(&db).await.unwrap();

        assert_eq!(after_first_run, sqlx::migrate!().iter().count() as i64);
        assert_eq!(applied(&db).await, after_first_run);
    }
}
