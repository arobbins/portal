use sqlx::PgExecutor;

pub const EVENT_RETENTION: time::Duration = time::Duration::days(395);

pub async fn delete_old_events(app: &crate::env::App) -> Result<u64, sqlx::Error> {
    query_delete_old_account_events(app.clock.now() - EVENT_RETENTION, &app.db).await
}

async fn query_delete_old_account_events(
    cutoff: time::OffsetDateTime,
    db: impl PgExecutor<'_>,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query!("DELETE FROM account_events WHERE created_at < $1", cutoff)
        .execute(db)
        .await?;

    Ok(result.rows_affected())
}
