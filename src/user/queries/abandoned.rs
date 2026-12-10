use sqlx::PgExecutor;

use crate::ids::UserId;

pub async fn query_lock_abandoned_signups(
    cutoff: time::OffsetDateTime,
    now: time::OffsetDateTime,
    db: impl PgExecutor<'_>,
) -> Result<Vec<UserId>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT id AS "id: UserId" FROM users WHERE password IS NULL AND created_at < $1 AND NOT EXISTS (SELECT 1 FROM user_tokens WHERE user_tokens.user_id = users.id AND user_tokens.expires_at > $2) FOR UPDATE SKIP LOCKED"#,
        cutoff,
        now,
    )
    .fetch_all(db)
    .await
}

pub async fn query_delete_abandoned_signups(
    user_ids: &[UserId],
    now: time::OffsetDateTime,
    db: impl PgExecutor<'_>,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query!(
        "DELETE FROM users WHERE id = ANY($1) AND password IS NULL AND NOT EXISTS (SELECT 1 FROM user_tokens WHERE user_tokens.user_id = users.id AND user_tokens.expires_at > $2)",
        &user_ids.iter().map(|id| id.get()).collect::<Vec<_>>(),
        now,
    )
    .execute(db)
    .await?;

    Ok(result.rows_affected())
}
