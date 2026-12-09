use serde_json::json;
use sqlx::PgExecutor;
use time::Duration;

use super::queries::{
    NewDevice, query_delete_device, query_delete_other_devices, query_delete_stale_devices,
    query_delete_user_devices, query_get_signed_in_device, query_insert_device,
    query_move_device_to_version, query_touch_device,
};
use super::user_agent::{clip_user_agent, describe_user_agent};
use crate::env::{App, Env};
use crate::ids::UserId;
use crate::secret::PublicIdKind;
use crate::user::events::{AccountEventKind, EventSource, record_event};
use crate::user::model::User;

pub const DEVICE_IDLE_LIMIT: Duration = Duration::days(1);
const LAST_SEEN_PRECISION: Duration = Duration::minutes(5);

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, strum::IntoStaticStr,
)]
#[strum(serialize_all = "snake_case")]
pub enum SignInMethod {
    Password,
    Passkey,
    PasswordReset,
    NewAccount,
}

impl SignInMethod {
    pub fn as_str(self) -> &'static str {
        self.into()
    }
}

pub async fn start_device(
    env: &Env<'_>,
    user: &User,
    user_agent: &str,
    method: SignInMethod,
) -> topcoat::Result<String> {
    let public_id = PublicIdKind::Device.generate();
    let user_agent = clip_user_agent(user_agent);
    let device = NewDevice {
        public_id: &public_id,
        user_id: user.id,
        session_version: user.session_version,
        user_agent: &user_agent,
        ip: env.ip.map(|ip| ip.to_string()),
    };
    let detail = json!({
        "device": public_id,
        "name": describe_user_agent(&user_agent),
        "method": method.as_str(),
    });

    let mut tx = env.db().begin().await?;
    query_insert_device(&device, &mut *tx).await?;
    let source = EventSource::browser(user.id);
    record_event(env, &source, AccountEventKind::SignedIn, detail, &mut *tx).await?;
    tx.commit().await?;

    Ok(public_id)
}

pub struct LoadedDevice {
    pub user: User,
    pub touched: bool,
}

pub async fn load_device(
    app: &App,
    user_id: UserId,
    public_id: &str,
) -> Result<Option<LoadedDevice>, sqlx::Error> {
    let Some(device) = query_get_signed_in_device(user_id, public_id, &app.db).await? else {
        return Ok(None);
    };
    let now = app.clock.now();
    let touched = now - device.last_seen_at >= LAST_SEEN_PRECISION;
    if touched {
        query_touch_device(public_id, now, &app.db).await?;
    }

    Ok(Some(LoadedDevice {
        user: device.user,
        touched,
    }))
}

pub async fn keep_device(
    app: &App,
    public_id: &str,
    from_version: i32,
    user: &User,
) -> Result<bool, sqlx::Error> {
    query_move_device_to_version(public_id, from_version, user, &app.db).await
}

pub async fn end_device(app: &App, user_id: UserId, public_id: &str) -> Result<(), sqlx::Error> {
    query_delete_device(user_id, public_id, &app.db).await?;
    Ok(())
}

pub async fn delete_stale_devices(app: &App) -> Result<u64, sqlx::Error> {
    query_delete_stale_devices(app.clock.now() - DEVICE_IDLE_LIMIT, &app.db).await
}

pub async fn end_other_devices(
    user_id: UserId,
    keep: &str,
    db: impl PgExecutor<'_>,
) -> Result<u64, sqlx::Error> {
    query_delete_other_devices(user_id, keep, db).await
}

pub async fn end_every_device(
    user_id: UserId,
    db: impl PgExecutor<'_>,
) -> Result<u64, sqlx::Error> {
    query_delete_user_devices(user_id, db).await
}
