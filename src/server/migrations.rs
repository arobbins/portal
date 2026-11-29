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

    #[sqlx::test(migrations = false)]
    async fn an_empty_database_is_brought_up_to_date_and_a_second_run_changes_nothing(db: PgPool) {
        apply(&db).await.unwrap();
        let after_first_run = applied(&db).await;
        apply(&db).await.unwrap();

        assert_eq!(after_first_run, sqlx::migrate!().iter().count() as i64);
        assert_eq!(applied(&db).await, after_first_run);
    }
}
