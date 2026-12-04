use serde_json::json;
use sqlx::PgPool;

use super::*;
use crate::action::{ActionError, Denied};
use crate::api::scope::ApiScope;
use crate::devices::lifecycle::{SignInMethod, start_device};
use crate::env::App;
use crate::ids::ApiTokenId;
use crate::user::events::{EventSource, record_event};
use crate::user::testing::active_user;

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
