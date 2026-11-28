use sqlx::PgExecutor;

use crate::user::model::{Role, User};

pub async fn query_update_user_email(
    user_id: i32,
    email: &str,
    db: impl PgExecutor<'_>,
) -> Result<Option<User>, sqlx::Error> {
    let updated = sqlx::query_as!(
        User,
        "UPDATE users SET email = $1, session_version = session_version + 1, updated_at = now() WHERE id = $2 AND verified_at IS NOT NULL AND NOT EXISTS (SELECT 1 FROM users WHERE email = $1) RETURNING id, name, email, password, role AS \"role: Role\", verified_at, session_version, webauthn_id, public_id, disabled_at, admin_granted_at, time_zone",
        email,
        user_id,
    )
    .fetch_optional(db)
    .await;

    match updated {
        Err(sqlx::Error::Database(error)) if error.is_unique_violation() => Ok(None),
        other => other,
    }
}

pub async fn query_set_password_and_verify_user(
    user_id: i32,
    password_hash: &str,
    db: impl PgExecutor<'_>,
) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as!(
        User,
        "UPDATE users SET password = $1, verified_at = now(), session_version = session_version + 1, updated_at = now() WHERE id = $2 AND password IS NULL RETURNING id, name, email, password, role AS \"role: Role\", verified_at, session_version, webauthn_id, public_id, disabled_at, admin_granted_at, time_zone",
        password_hash,
        user_id,
    )
    .fetch_optional(db)
    .await
}

pub async fn query_update_password(
    user_id: i32,
    password_hash: &str,
    db: impl PgExecutor<'_>,
) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as!(
        User,
        "UPDATE users SET password = $1, session_version = session_version + 1, updated_at = now() WHERE id = $2 AND verified_at IS NOT NULL RETURNING id, name, email, password, role AS \"role: Role\", verified_at, session_version, webauthn_id, public_id, disabled_at, admin_granted_at, time_zone",
        password_hash,
        user_id,
    )
    .fetch_optional(db)
    .await
}

pub async fn query_change_password(
    user_id: i32,
    from_version: i32,
    password_hash: &str,
    db: impl PgExecutor<'_>,
) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as!(
        User,
        "UPDATE users SET password = $1, session_version = session_version + 1, updated_at = now() WHERE id = $2 AND session_version = $3 AND verified_at IS NOT NULL RETURNING id, name, email, password, role AS \"role: Role\", verified_at, session_version, webauthn_id, public_id, disabled_at, admin_granted_at, time_zone",
        password_hash,
        user_id,
        from_version,
    )
    .fetch_optional(db)
    .await
}

pub async fn query_bump_session_version(
    user_id: i32,
    from_version: i32,
    db: impl PgExecutor<'_>,
) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as!(
        User,
        "UPDATE users SET session_version = session_version + 1, updated_at = now() WHERE id = $1 AND session_version = $2 RETURNING id, name, email, password, role AS \"role: Role\", verified_at, session_version, webauthn_id, public_id, disabled_at, admin_granted_at, time_zone",
        user_id,
        from_version,
    )
    .fetch_optional(db)
    .await
}
