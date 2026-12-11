use axum::http::HeaderMap;
use sqlx::PgConnection;
use time::Duration;

use super::emails::{SignInNotice, new_sign_in_email};
use super::lifecycle::SignInMethod;
use super::user_agent::describe_user_agent;
use crate::account::tabs::AccountSection;
use crate::env::{App, Env};
use crate::ids::UserId;
use crate::jobs::enqueue;
use crate::mail::SendEmail;
use crate::preferences::notifications::NotificationTopic;
use crate::preferences::sends;
use crate::preferences::unsubscribe::unsubscribe_path;
use crate::rate_limit::Browser;
use crate::secret::{hash_secret, random_base62};
use crate::user::model::User;
use crate::web::{CookieAttributes, cookie_header, read_cookie};
use queries::{
    query_delete_known_devices, query_delete_stale_known_devices, query_insert_known_device,
    query_is_known_device, query_touch_known_device,
};

mod queries;

pub const KNOWN_DEVICE_COOKIE: &str = "known_device";
pub const KNOWN_DEVICE_LIFETIME: Duration = Duration::days(400);
const TOKEN_LENGTH: usize = 32;

pub fn known_device_token(headers: &HeaderMap) -> Option<String> {
    read_cookie(headers, KNOWN_DEVICE_COOKIE)
        .filter(|token| is_well_formed(token))
        .map(str::to_string)
}

pub fn known_device_cookie(token: &str, secure: bool) -> String {
    cookie_header(
        KNOWN_DEVICE_COOKIE,
        token,
        CookieAttributes {
            max_age_seconds: KNOWN_DEVICE_LIFETIME.whole_seconds(),
            http_only: true,
            secure,
        },
    )
}

fn is_well_formed(token: &str) -> bool {
    token.len() == TOKEN_LENGTH && token.chars().all(|c| c.is_ascii_alphanumeric())
}

fn alerts_for(method: SignInMethod) -> bool {
    match method {
        SignInMethod::Password | SignInMethod::Passkey => true,
        SignInMethod::PasswordReset | SignInMethod::NewAccount => false,
    }
}

pub async fn browser_for(
    env: &Env<'_>,
    email: &str,
    token: Option<&str>,
) -> Result<Browser, sqlx::Error> {
    let Some(token) = token.filter(|token| is_well_formed(token)) else {
        return Ok(Browser::Unknown);
    };
    let known = query_is_known_device(email, &hash_secret(token), env.db()).await?;
    Ok(if known {
        Browser::Known
    } else {
        Browser::Unknown
    })
}

pub async fn recognize_device(
    env: &Env<'_>,
    user: &User,
    token: Option<&str>,
    method: SignInMethod,
    user_agent: &str,
) -> topcoat::Result<String> {
    let token = token
        .filter(|token| is_well_formed(token))
        .map_or_else(|| random_base62(TOKEN_LENGTH), str::to_string);
    let hash = hash_secret(&token);
    if query_touch_known_device(user.id, &hash, env.now(), env.db()).await? {
        return Ok(token);
    }

    let alert = alerts_for(method) && may_alert(env, user).await?;
    let mut tx = env.db().begin().await?;
    query_insert_known_device(user.id, &hash, &mut *tx).await?;
    if alert {
        queue_alert(env, user, user_agent, &mut tx).await?;
    }
    tx.commit().await?;

    Ok(token)
}

async fn may_alert(env: &Env<'_>, user: &User) -> Result<bool, sqlx::Error> {
    let wanted = {
        let mut db = env.db().acquire().await?;
        sends(user.id, NotificationTopic::SignInAlerts, &mut db).await?
    };
    Ok(wanted && env.limits().allow_security_email_to(&user.email).await?)
}

async fn queue_alert(
    env: &Env<'_>,
    user: &User,
    user_agent: &str,
    tx: &mut PgConnection,
) -> topcoat::Result<()> {
    let ip = env.ip.map(|ip| ip.to_string());
    let secret = &env.app.config.app_secret;
    let unsubscribe = unsubscribe_path(secret, user, NotificationTopic::SignInAlerts);
    let notice = SignInNotice {
        device: &describe_user_agent(user_agent),
        ip: ip.as_deref(),
        when: &user.zone().date_time(env.now()),
        devices_url: &env.app.url(&AccountSection::Devices.path()),
        settings_url: &env.app.url(&AccountSection::Notifications.path()),
        unsubscribe_url: &env.app.url(&unsubscribe),
    };
    let email = new_sign_in_email(&user.email, &notice);
    enqueue(&SendEmail(email), &mut *tx).await?;
    Ok(())
}

pub async fn forget_devices_of(user_id: UserId, tx: &mut PgConnection) -> Result<u64, sqlx::Error> {
    query_delete_known_devices(user_id, &mut *tx).await
}

pub async fn forget_unseen_devices(app: &App) -> Result<u64, sqlx::Error> {
    query_delete_stale_known_devices(app.clock.now() - KNOWN_DEVICE_LIFETIME, &app.db).await
}

#[cfg(test)]
mod tests;
