use serde_json::json;
use sqlx::PgPool;

use super::summary::joined;
use super::*;
use crate::action::{ActionError, ConnectedApp, Denied};
use crate::api::scope::ApiScope;
use crate::devices::lifecycle::{SignInMethod, start_device};
use crate::env::{App, Env};
use crate::ids::{ApiTokenId, ConnectionId};
use crate::oauth::actions::{Connection, list_connected_apps};
use crate::oauth::app_label;
use crate::oauth::testing::{approve, named_client, start_request};
use crate::user::events::{EventSource, TermsEventKind, record_event};
use crate::user::model::User;
use crate::user::testing::active_user;
use std::sync::Arc;

const SAFARI: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1";

#[test]
fn every_event_kind_has_its_own_summary() {
    let detail = json!({ "name": "Laptop", "devices": 2, "method": "passkey" });

    for kind in AccountEventKind::ALL {
        assert_ne!(
            summarize(kind, &detail),
            "Account changed",
            "{}",
            kind.as_str()
        );
    }
    assert_eq!(
        summarize(AccountEventKind::SignedIn, &detail),
        "Signed in with a passkey"
    );
    assert_eq!(
        summarize(AccountEventKind::ApiTokenCreated, &detail),
        "API token “Laptop” created"
    );
    assert_eq!(
        summarize(
            AccountEventKind::OtherDevicesSignedOut,
            &json!({ "devices": 1 })
        ),
        "1 other device signed out"
    );
}

#[test]
fn terms_entries_name_the_version_and_never_call_shown_agreed() {
    let detail = json!({ "version": "2026-11-29" });

    assert_eq!(
        summarize(AccountEventKind::Terms(TermsEventKind::Agreed), &detail),
        "Agreed to the Terms (version 2026-11-29)"
    );
    assert_eq!(
        summarize(AccountEventKind::Terms(TermsEventKind::Shown), &detail),
        "Shown the updated Terms (version 2026-11-29)"
    );
}

#[test]
fn profile_changes_name_the_fields_but_never_their_values() {
    let profile = AccountEventKind::ProfileUpdated;

    assert_eq!(
        summarize(profile, &json!({ "fields": ["name"] })),
        "Name changed"
    );
    assert_eq!(
        summarize(profile, &json!({ "fields": [] })),
        "Profile updated"
    );
    assert_eq!(
        summarize(profile, &json!({ "fields": ["name", "photo"] })),
        "Profile updated"
    );
    assert_eq!(summarize(profile, &json!({})), "Profile updated");
}

#[test]
fn changed_fields_are_joined_like_a_sentence() {
    assert_eq!(joined(&["name"]), "name");
    assert_eq!(joined(&["name", "photo"]), "name and photo");
    assert_eq!(joined(&["name", "photo", "bio"]), "name, photo and bio");
}

#[test]
fn sign_in_alert_changes_say_on_or_off() {
    let kind = AccountEventKind::NotificationsUpdated;

    assert_eq!(
        summarize(kind, &json!({ "sign_in_alerts": true })),
        "Sign-in alerts turned on"
    );
    assert_eq!(
        summarize(kind, &json!({ "sign_in_alerts": false })),
        "Sign-in alerts turned off"
    );
    assert_eq!(summarize(kind, &json!({})), "Notification settings changed");
}

#[test]
fn time_zone_changes_name_the_new_zone() {
    let kind = AccountEventKind::TimeZoneChanged;

    assert_eq!(
        summarize(kind, &json!({ "time_zone": "Europe/Paris" })),
        "Time zone changed to Europe/Paris"
    );
    assert_eq!(summarize(kind, &json!({})), "Time zone changed");
}

#[sqlx::test]
async fn recent_activity_is_newest_first_and_names_the_device(db: PgPool) {
    let user = active_user("history@example.test", &db).await;
    let app = App::for_tests(db.clone());
    let env = app.env("198.51.100.4".parse().ok());
    start_device(&env, &user, SAFARI, SignInMethod::Passkey)
        .await
        .unwrap();
    let source = EventSource::browser(user.id);
    record_event(
        &env,
        &source,
        AccountEventKind::PasswordChanged,
        json!({}),
        &db,
    )
    .await
    .unwrap();

    let activity = list_recent_activity(&env, &Caller::browser(user.clone()))
        .await
        .unwrap()
        .unwrap();

    let summaries: Vec<&str> = activity.iter().map(|item| item.summary.as_str()).collect();
    assert_eq!(summaries, ["Password changed", "Signed in with a passkey"]);
    assert_eq!(activity[1].device.as_deref(), Some("Safari on iOS"));
    assert_eq!(activity[1].ip.as_deref(), Some("198.51.100.4"));
    assert_eq!(activity[1].by, None);
}

#[sqlx::test]
async fn recent_activity_shows_only_the_latest_events(db: PgPool) {
    let user = active_user("busy@example.test", &db).await;
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let source = EventSource::browser(user.id);
    for _ in 0..RECENT_ACTIVITY_LIMIT + 5 {
        record_event(
            &env,
            &source,
            AccountEventKind::ProfileUpdated,
            json!({}),
            &db,
        )
        .await
        .unwrap();
    }

    let activity = list_recent_activity(&env, &Caller::browser(user))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(activity.len() as i64, RECENT_ACTIVITY_LIMIT);
}

#[sqlx::test]
async fn api_tokens_cannot_read_the_activity_log(db: PgPool) {
    let user = active_user("private@example.test", &db).await;
    let app = App::for_tests(db.clone());
    let token = Caller::api_token(user, ApiTokenId::new(1), ApiScope::ALL.to_vec());

    let outcome = list_recent_activity(&app.env(None), &token).await.unwrap();

    assert_eq!(outcome, Err(ActionError::Denied(Denied::BrowserOnly)));
}

async fn connected(env: &Env<'_>, user: &Arc<User>, name: &str) -> Connection {
    let client = named_client(name, env.db()).await;
    let request = start_request(env, &client, "profile:read").await;
    approve(env, user, &request, &[ApiScope::ProfileRead]).await;
    let apps = list_connected_apps(env, &Caller::browser(user.clone()))
        .await
        .unwrap()
        .unwrap();
    apps.into_iter().find(|app| app.name == name).unwrap()
}

fn acting_as(user: &Arc<User>, app: &Connection) -> Caller {
    Caller::connected_app(
        user.clone(),
        ConnectedApp {
            connection_id: ConnectionId::new(1),
            public_id: app.id.clone(),
            scopes: ApiScope::ALL.to_vec(),
            label: app_label(&app.name, &app.return_host),
        },
    )
}

#[sqlx::test]
async fn an_app_s_activity_is_only_what_that_connection_did(db: PgPool) {
    let user = active_user("watched@example.test", &db).await;
    let other = active_user("elsewhere@example.test", &db).await;
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let claude = connected(&env, &user, "Claude").await;
    let cursor = connected(&env, &user, "Cursor").await;
    let events = [
        (
            EventSource::of(&acting_as(&user, &claude)),
            AccountEventKind::ProfileUpdated,
            json!({ "fields": ["name"] }),
        ),
        (
            EventSource::of(&acting_as(&user, &cursor)),
            AccountEventKind::TimeZoneChanged,
            json!({ "zone": "Europe/Paris" }),
        ),
        (
            EventSource::browser(user.id),
            AccountEventKind::PasswordChanged,
            json!({}),
        ),
        (
            EventSource::of(&acting_as(&other, &claude)),
            AccountEventKind::PasswordChanged,
            json!({}),
        ),
    ];
    for (source, kind, detail) in events {
        record_event(&env, &source, kind, detail, &db)
            .await
            .unwrap();
    }

    let activity = list_app_activity(&env, &Caller::browser(user.clone()), &claude.id)
        .await
        .unwrap()
        .unwrap()
        .unwrap();

    let label = app_label(&claude.name, &claude.return_host);
    assert_eq!(activity.label, label);
    let summaries: Vec<&str> = activity
        .entries
        .iter()
        .map(|item| item.summary.as_str())
        .collect();
    assert_eq!(
        summaries,
        ["Name changed".to_string(), format!("Connected {label}")]
    );
    assert_eq!(activity.entries[0].by, Some(format!("By {label}")));
}

#[sqlx::test]
async fn an_unknown_or_another_account_s_app_has_no_activity_to_show(db: PgPool) {
    let user = active_user("looker@example.test", &db).await;
    let other = active_user("owner@example.test", &db).await;
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let theirs = connected(&env, &other, "Theirs").await;
    let browser = Caller::browser(user.clone());

    for id in [theirs.id.as_str(), "app_unknown"] {
        let outcome = list_app_activity(&env, &browser, id).await.unwrap();
        assert_eq!(outcome, Ok(None), "{id}");
    }
}

#[sqlx::test]
async fn tokens_and_apps_cannot_read_an_app_s_activity(db: PgPool) {
    let user = active_user("app-private@example.test", &db).await;
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let claude = connected(&env, &user, "Claude").await;
    let token = Caller::api_token(user.clone(), ApiTokenId::new(1), ApiScope::ALL.to_vec());

    for caller in [token, acting_as(&user, &claude)] {
        let outcome = list_app_activity(&env, &caller, &claude.id).await.unwrap();
        assert_eq!(outcome, Err(ActionError::Denied(Denied::BrowserOnly)));
    }
}
