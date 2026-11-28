use sqlx::PgExecutor;

use crate::ids::UserId;
use crate::user::model::{Role, User};

macro_rules! user_query {
    ($before:literal, $after:literal $(, $argument:expr)* $(,)?) => {
        sqlx::query_as!(
            User,
            $before
                + r#"id AS "id: UserId", name, email, password, role AS "role: Role", verified_at, session_version, webauthn_id, public_id, disabled_at, admin_granted_at, time_zone"#
                + $after
            $(, $argument)*
        )
    };
}

mod credentials;

pub use credentials::*;

pub struct NewUser<'a> {
    pub name: &'a str,
    pub email: &'a str,
}

pub async fn query_insert_user(
    new_user: &NewUser<'_>,
    db: impl PgExecutor<'_>,
) -> Result<Option<UserId>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"INSERT INTO users (name, email) VALUES ($1, $2) ON CONFLICT (email) DO NOTHING RETURNING id AS "id: UserId""#,
        new_user.name,
        new_user.email,
    )
    .fetch_optional(db)
    .await
}

pub async fn query_get_user_by_id(
    user_id: UserId,
    db: impl PgExecutor<'_>,
) -> Result<Option<User>, sqlx::Error> {
    user_query!("SELECT ", " FROM users WHERE id = $1", user_id.get(),)
        .fetch_optional(db)
        .await
}

pub async fn query_get_user_created_at(
    user_id: UserId,
    db: impl PgExecutor<'_>,
) -> Result<time::OffsetDateTime, sqlx::Error> {
    sqlx::query_scalar!("SELECT created_at FROM users WHERE id = $1", user_id.get())
        .fetch_one(db)
        .await
}

pub async fn query_get_user_by_email(
    email: &str,
    db: impl PgExecutor<'_>,
) -> Result<Option<User>, sqlx::Error> {
    user_query!("SELECT ", " FROM users WHERE email = $1", email,)
        .fetch_optional(db)
        .await
}

pub async fn query_get_user_by_webauthn_id(
    webauthn_id: uuid::Uuid,
    db: impl PgExecutor<'_>,
) -> Result<Option<User>, sqlx::Error> {
    user_query!("SELECT ", " FROM users WHERE webauthn_id = $1", webauthn_id,)
        .fetch_optional(db)
        .await
}

pub async fn query_update_user_time_zone(
    user_id: UserId,
    time_zone: &str,
    db: impl PgExecutor<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE users SET time_zone = $1, updated_at = now() WHERE id = $2",
        time_zone,
        user_id.get()
    )
    .execute(db)
    .await?;

    Ok(())
}

pub async fn query_update_user_name(
    user_id: UserId,
    name: &str,
    db: impl PgExecutor<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE users SET name = $1, updated_at = now() WHERE id = $2",
        name,
        user_id.get()
    )
    .execute(db)
    .await?;

    Ok(())
}

pub async fn query_delete_user(
    user_id: UserId,
    db: impl PgExecutor<'_>,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query!("DELETE FROM users WHERE id = $1", user_id.get())
        .execute(db)
        .await?;

    Ok(result.rows_affected() == 1)
}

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

pub async fn query_get_user_by_public_id(
    public_id: &str,
    db: impl PgExecutor<'_>,
) -> Result<Option<User>, sqlx::Error> {
    user_query!(
        r#"SELECT "#,
        r#" FROM users WHERE public_id = $1"#,
        public_id,
    )
    .fetch_optional(db)
    .await
}

pub async fn query_lock_user_by_public_id(
    public_id: &str,
    db: impl PgExecutor<'_>,
) -> Result<Option<User>, sqlx::Error> {
    user_query!(
        r#"SELECT "#,
        r#" FROM users WHERE public_id = $1 FOR UPDATE"#,
        public_id,
    )
    .fetch_optional(db)
    .await
}

pub async fn query_lock_user(
    user_id: UserId,
    db: impl PgExecutor<'_>,
) -> Result<bool, sqlx::Error> {
    let locked = sqlx::query_scalar!(
        "SELECT id FROM users WHERE id = $1 FOR NO KEY UPDATE",
        user_id.get()
    )
    .fetch_optional(db)
    .await?;
    Ok(locked.is_some())
}

pub async fn query_disable_user(
    user_id: UserId,
    disabled_at: time::OffsetDateTime,
    db: impl PgExecutor<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE users SET disabled_at = $1, session_version = session_version + 1, updated_at = now() WHERE id = $2",
        disabled_at,
        user_id.get(),
    )
    .execute(db)
    .await?;

    Ok(())
}

pub async fn query_enable_user(
    user_id: UserId,
    db: impl PgExecutor<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE users SET disabled_at = NULL, updated_at = now() WHERE id = $1",
        user_id.get(),
    )
    .execute(db)
    .await?;

    Ok(())
}

pub async fn query_set_role_by_email(
    email: &str,
    role: Role,
    db: impl PgExecutor<'_>,
) -> Result<Option<UserId>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"UPDATE users SET role = $1, admin_granted_at = CASE WHEN $1 = 'admin' THEN now() END, updated_at = now() WHERE email = $2 AND role <> $1 RETURNING id AS "id: UserId""#,
        role as Role,
        email,
    )
    .fetch_optional(db)
    .await
}
