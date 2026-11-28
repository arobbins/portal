use sqlx::PgExecutor;

use crate::auth::links::TokenPurpose;
use crate::ids::UserId;

pub struct NewUserToken<'a> {
    pub user_id: UserId,
    pub purpose: TokenPurpose,
    pub token_hash: &'a str,
    pub payload: Option<&'a str>,
    pub expires_at: time::OffsetDateTime,
}

pub async fn query_insert_user_token(
    token: &NewUserToken<'_>,
    db: impl PgExecutor<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO user_tokens (user_id, purpose, token_hash, payload, expires_at) VALUES ($1, $2, $3, $4, $5)",
        token.user_id.get(),
        token.purpose.as_str(),
        token.token_hash,
        token.payload,
        token.expires_at,
    )
    .execute(db)
    .await?;

    Ok(())
}

pub async fn query_get_valid_user_token(
    purpose: TokenPurpose,
    token_hash: &str,
    now: time::OffsetDateTime,
    db: impl PgExecutor<'_>,
) -> Result<Option<UserId>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT user_id AS "user_id: UserId" FROM user_tokens WHERE purpose = $1 AND token_hash = $2 AND expires_at > $3 AND user_id IN (SELECT id FROM users WHERE disabled_at IS NULL)"#,
        purpose.as_str(),
        token_hash,
        now,
    )
    .fetch_optional(db)
    .await
}

pub struct LinkPayload {
    pub user_id: UserId,
    pub payload: String,
}

pub async fn query_get_valid_user_token_payload(
    purpose: TokenPurpose,
    token_hash: &str,
    now: time::OffsetDateTime,
    db: impl PgExecutor<'_>,
) -> Result<Option<LinkPayload>, sqlx::Error> {
    sqlx::query_as!(
        LinkPayload,
        r#"SELECT user_id AS "user_id: UserId", payload AS "payload!" FROM user_tokens WHERE purpose = $1 AND token_hash = $2 AND expires_at > $3 AND payload IS NOT NULL AND user_id IN (SELECT id FROM users WHERE disabled_at IS NULL)"#,
        purpose.as_str(),
        token_hash,
        now,
    )
    .fetch_optional(db)
    .await
}

pub async fn query_consume_user_token_payload(
    purpose: TokenPurpose,
    token_hash: &str,
    now: time::OffsetDateTime,
    db: impl PgExecutor<'_>,
) -> Result<Option<LinkPayload>, sqlx::Error> {
    sqlx::query_as!(
        LinkPayload,
        r#"DELETE FROM user_tokens WHERE purpose = $1 AND token_hash = $2 AND expires_at > $3 AND payload IS NOT NULL AND user_id IN (SELECT id FROM users WHERE disabled_at IS NULL) RETURNING user_id AS "user_id: UserId", payload AS "payload!""#,
        purpose.as_str(),
        token_hash,
        now,
    )
    .fetch_optional(db)
    .await
}

pub async fn query_consume_user_token(
    purpose: TokenPurpose,
    token_hash: &str,
    now: time::OffsetDateTime,
    db: impl PgExecutor<'_>,
) -> Result<Option<UserId>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"DELETE FROM user_tokens WHERE purpose = $1 AND token_hash = $2 AND expires_at > $3 AND user_id IN (SELECT id FROM users WHERE disabled_at IS NULL) RETURNING user_id AS "user_id: UserId""#,
        purpose.as_str(),
        token_hash,
        now,
    )
    .fetch_optional(db)
    .await
}

pub async fn query_delete_user_tokens(
    user_id: UserId,
    purpose: TokenPurpose,
    db: impl PgExecutor<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "DELETE FROM user_tokens WHERE user_id = $1 AND purpose = $2",
        user_id.get(),
        purpose.as_str(),
    )
    .execute(db)
    .await?;

    Ok(())
}

pub async fn query_delete_all_user_tokens(
    user_id: UserId,
    db: impl PgExecutor<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!("DELETE FROM user_tokens WHERE user_id = $1", user_id.get())
        .execute(db)
        .await?;

    Ok(())
}

pub async fn query_delete_expired_user_tokens(
    now: time::OffsetDateTime,
    db: impl PgExecutor<'_>,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query!("DELETE FROM user_tokens WHERE expires_at <= $1", now)
        .execute(db)
        .await?;

    Ok(result.rows_affected())
}
