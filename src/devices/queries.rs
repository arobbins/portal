use sqlx::PgExecutor;
use time::OffsetDateTime;

use crate::ids::UserId;
use crate::user::model::{Role, User};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub public_id: String,
    pub user_agent: String,
    pub ip: Option<String>,
    pub created_at: OffsetDateTime,
    pub last_seen_at: OffsetDateTime,
}

pub struct NewDevice<'a> {
    pub public_id: &'a str,
    pub user_id: UserId,
    pub session_version: i32,
    pub user_agent: &'a str,
    pub ip: Option<String>,
}

pub struct SignedInDevice {
    pub user: User,
    pub last_seen_at: OffsetDateTime,
}

pub async fn query_insert_device(
    device: &NewDevice<'_>,
    db: impl PgExecutor<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO user_devices (public_id, user_id, session_version, user_agent, ip) VALUES ($1, $2, $3, $4, $5)",
        device.public_id,
        device.user_id.get(),
        device.session_version,
        device.user_agent,
        device.ip,
    )
    .execute(db)
    .await?;

    Ok(())
}

pub async fn query_get_signed_in_device(
    user_id: UserId,
    public_id: &str,
    db: impl PgExecutor<'_>,
) -> Result<Option<SignedInDevice>, sqlx::Error> {
    let row = sqlx::query!(
        r#"SELECT u.id AS "id: UserId", u.name, u.email, u.password, u.role AS "role: Role", u.verified_at, u.session_version, u.webauthn_id, u.public_id, u.disabled_at, u.admin_granted_at, u.time_zone, d.last_seen_at
        FROM user_devices d JOIN users u ON u.id = d.user_id
        WHERE d.public_id = $1 AND d.user_id = $2 AND d.session_version = u.session_version AND u.disabled_at IS NULL"#,
        public_id,
        user_id.get(),
    )
    .fetch_optional(db)
    .await?;

    Ok(row.map(|row| SignedInDevice {
        user: User {
            id: row.id,
            name: row.name,
            email: row.email,
            password: row.password,
            role: row.role,
            verified_at: row.verified_at,
            session_version: row.session_version,
            webauthn_id: row.webauthn_id,
            public_id: row.public_id,
            disabled_at: row.disabled_at,
            admin_granted_at: row.admin_granted_at,
            time_zone: row.time_zone,
        },
        last_seen_at: row.last_seen_at,
    }))
}

pub async fn query_touch_device(
    public_id: &str,
    now: OffsetDateTime,
    db: impl PgExecutor<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE user_devices SET last_seen_at = $1 WHERE public_id = $2",
        now,
        public_id,
    )
    .execute(db)
    .await?;

    Ok(())
}

pub async fn query_move_device_to_version(
    public_id: &str,
    from_version: i32,
    user: &User,
    db: impl PgExecutor<'_>,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query!(
        "UPDATE user_devices SET session_version = $1 WHERE public_id = $2 AND user_id = $3 AND session_version IN ($1, $4)",
        user.session_version,
        public_id,
        user.id.get(),
        from_version,
    )
    .execute(db)
    .await?;

    Ok(result.rows_affected() == 1)
}

pub async fn query_list_devices(
    user_id: UserId,
    db: impl PgExecutor<'_>,
) -> Result<Vec<Device>, sqlx::Error> {
    sqlx::query_as!(
        Device,
        "SELECT d.public_id, d.user_agent, d.ip, d.created_at, d.last_seen_at FROM user_devices d JOIN users u ON u.id = d.user_id WHERE d.user_id = $1 AND d.session_version = u.session_version ORDER BY d.last_seen_at DESC",
        user_id.get(),
    )
    .fetch_all(db)
    .await
}

pub async fn query_delete_device(
    user_id: UserId,
    public_id: &str,
    db: impl PgExecutor<'_>,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar!(
        "DELETE FROM user_devices d USING users u WHERE u.id = d.user_id AND d.user_id = $1 AND d.public_id = $2 AND d.session_version = u.session_version RETURNING d.user_agent",
        user_id.get(),
        public_id,
    )
    .fetch_optional(db)
    .await
}

pub async fn query_delete_other_devices(
    user_id: UserId,
    keep: &str,
    db: impl PgExecutor<'_>,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query!(
        "DELETE FROM user_devices WHERE user_id = $1 AND public_id <> $2",
        user_id.get(),
        keep,
    )
    .execute(db)
    .await?;

    Ok(result.rows_affected())
}

pub async fn query_delete_stale_devices(
    idle_since: OffsetDateTime,
    db: impl PgExecutor<'_>,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query!(
        "DELETE FROM user_devices d USING users u WHERE u.id = d.user_id AND (d.last_seen_at < $1 OR d.session_version <> u.session_version)",
        idle_since,
    )
    .execute(db)
    .await?;

    Ok(result.rows_affected())
}

pub async fn query_delete_user_devices(
    user_id: UserId,
    db: impl PgExecutor<'_>,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query!("DELETE FROM user_devices WHERE user_id = $1", user_id.get())
        .execute(db)
        .await?;

    Ok(result.rows_affected())
}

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
