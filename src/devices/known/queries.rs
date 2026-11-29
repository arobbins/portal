use sqlx::PgExecutor;
use time::OffsetDateTime;

use crate::ids::UserId;

pub async fn query_touch_known_device(
    user_id: UserId,
    token_hash: &str,
    now: OffsetDateTime,
    db: impl PgExecutor<'_>,
) -> Result<bool, sqlx::Error> {
    let touched = sqlx::query!(
        "UPDATE known_devices SET last_seen_at = $3 WHERE user_id = $1 AND token_hash = $2",
        user_id.get(),
        token_hash,
        now,
    )
    .execute(db)
    .await?;

    Ok(touched.rows_affected() > 0)
}

pub async fn query_is_known_device(
    email: &str,
    token_hash: &str,
    db: impl PgExecutor<'_>,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM known_devices JOIN users ON users.id = known_devices.user_id WHERE users.email = $1 AND known_devices.token_hash = $2) AS "known!""#,
        email,
        token_hash,
    )
    .fetch_one(db)
    .await
}

pub async fn query_insert_known_device(
    user_id: UserId,
    token_hash: &str,
    db: impl PgExecutor<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO known_devices (user_id, token_hash) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        user_id.get(),
        token_hash,
    )
    .execute(db)
    .await?;

    Ok(())
}

pub async fn query_delete_known_devices(
    user_id: UserId,
    db: impl PgExecutor<'_>,
) -> Result<u64, sqlx::Error> {
    let deleted = sqlx::query!(
        "DELETE FROM known_devices WHERE user_id = $1",
        user_id.get()
    )
    .execute(db)
    .await?;

    Ok(deleted.rows_affected())
}

pub async fn query_delete_stale_known_devices(
    before: OffsetDateTime,
    db: impl PgExecutor<'_>,
) -> Result<u64, sqlx::Error> {
    let deleted = sqlx::query!("DELETE FROM known_devices WHERE last_seen_at < $1", before)
        .execute(db)
        .await?;

    Ok(deleted.rows_affected())
}
