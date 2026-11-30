use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::put;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::json;
use sqlx::PgPool;

use super::reactivate::Reactivated;
use super::webhook::{Handled, ReportReply};
use super::*;
use crate::action::{ActionError, Caller, TooManyAttempts};
use crate::auth::actions::{PasswordResetJob, RequestPasswordReset, request_password_reset};
use crate::config::Config;
use crate::deliverability::model::EmailDelivery;
use crate::devices::known::recognize_device;
use crate::devices::lifecycle::SignInMethod;
use crate::env::App;
use crate::jobs::{Handler, Worker};
use crate::profile::export::profile_export;
use crate::rate_limit::REACTIVATIONS_PER_ACCOUNT_PER_HOUR;
use crate::user::model::User;
use crate::user::testing::active_user;

const USER: &str = "hook";
const PASSWORD: &str = "hook-password";
const FIREFOX: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0";

#[derive(Default)]
struct Fake {
    refuse: Mutex<bool>,
    activated: Mutex<Vec<i64>>,
}

async fn activate(State(fake): State<Arc<Fake>>, Path(id): Path<i64>) -> (StatusCode, String) {
    fake.activated.lock().unwrap().push(id);
    if *fake.refuse.lock().unwrap() {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "ErrorCode": 701 }).to_string(),
        );
    }
    (StatusCode::OK, json!({ "Message": "OK" }).to_string())
}

async fn fake_postmark() -> (String, Arc<Fake>) {
    let fake = Arc::new(Fake::default());
    let router = Router::new()
        .route("/bounces/{id}/activate", put(activate))
        .with_state(fake.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await });
    (base, fake)
}

fn app_at(base: &str, webhook: bool, db: &PgPool) -> App {
    let base = base.to_string();
    let config = Config::from_lookup(move |key| match key {
        "APP_BASE_URL" => Some("http://localhost".to_string()),
        "MAIL_TRANSPORT" => Some("log".to_string()),
        "APP_SECRET" => Some(crate::config::TEST_APP_SECRET.to_string()),
        "POSTMARK_SERVER_TOKEN" => Some("server-token".to_string()),
        "POSTMARK_API_BASE" => Some(base.clone()),
        "POSTMARK_WEBHOOK_USER" if webhook => Some(USER.to_string()),
        "POSTMARK_WEBHOOK_PASSWORD" if webhook => Some(PASSWORD.to_string()),
        _ => None,
    })
    .unwrap();
    App {
        config: Arc::new(config),
        ..App::for_tests(db.clone())
    }
}

fn app(db: &PgPool) -> App {
    app_at("http://127.0.0.1:9", true, db)
}

fn basic(user: &str, password: &str) -> String {
    format!("Basic {}", STANDARD.encode(format!("{user}:{password}")))
}

fn report(email: &str, kind: &str, id: i64) -> Vec<u8> {
    let record = if kind == "SpamComplaint" {
        "SpamComplaint"
    } else {
        "Bounce"
    };
    json!({ "RecordType": record, "Type": kind, "ID": id, "Email": email, "BouncedAt": "2026-01-15T10:00:00Z" })
        .to_string()
        .into_bytes()
}

async fn post(app: &App, auth: Option<&str>, body: &[u8]) -> ReportReply {
    receive_postmark_report(&app.env(None), auth, body)
        .await
        .unwrap()
}

async fn deliver(app: &App, email: &str, kind: &str, id: i64) -> ReportReply {
    post(app, Some(&basic(USER, PASSWORD)), &report(email, kind, id)).await
}

async fn delivery(app: &App, user: &User) -> EmailDelivery {
    email_delivery_of(&app.env(None), user.id).await.unwrap()
}

async fn events(db: &PgPool, user: &User) -> Vec<(String, String)> {
    sqlx::query!(
        "SELECT kind, channel FROM account_events WHERE user_id = $1 AND kind LIKE 'email_%' ORDER BY id",
        user.id.get()
    )
    .fetch_all(db)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.kind, row.channel))
    .collect()
}

async fn emails_to(db: &PgPool, email: &str, subject: &str) -> usize {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM jobs WHERE kind = 'send_email' AND payload->>'to' = $1 AND payload->>'subject' = $2"#,
        email,
        subject,
    )
    .fetch_one(db)
    .await
    .unwrap() as usize
}

#[sqlx::test]
async fn without_credentials_configured_the_webhook_is_not_there(db: PgPool) {
    let app = app_at("http://127.0.0.1:9", false, &db);
    let user = active_user("off@example.test", &db).await;

    let reply = deliver(&app, &user.email, "HardBounce", 1).await;

    assert_eq!(reply, ReportReply::NotConfigured);
    assert_eq!(reply.status(), StatusCode::NOT_FOUND);
    assert_eq!(delivery(&app, &user).await, EmailDelivery::Ok);
}

#[sqlx::test]
async fn wrong_or_missing_credentials_get_401_and_change_nothing(db: PgPool) {
    let app = app(&db);
    let user = active_user("forged@example.test", &db).await;
    let body = report(&user.email, "HardBounce", 1);

    for auth in [
        None,
        Some(basic(USER, "wrong")),
        Some(basic("other", PASSWORD)),
    ] {
        let reply = post(&app, auth.as_deref(), &body).await;
        assert_eq!(reply, ReportReply::Unauthorized);
        assert_eq!(reply.status(), StatusCode::UNAUTHORIZED);
    }
    assert_eq!(delivery(&app, &user).await, EmailDelivery::Ok);
    assert_eq!(
        deliver(&app, &user.email, "HardBounce", 1).await,
        ReportReply::Accepted(Handled::Marked)
    );
}

#[sqlx::test]
async fn a_hard_bounce_marks_the_account_once_and_a_repeat_is_accepted(db: PgPool) {
    let app = app(&db);
    let user = active_user("bounced@example.test", &db).await;

    let first = deliver(&app, "Bounced@Example.test", "HardBounce", 7).await;
    let again = deliver(&app, &user.email, "HardBounce", 7).await;

    assert_eq!(first, ReportReply::Accepted(Handled::Marked));
    assert_eq!(again, ReportReply::Accepted(Handled::Repeated));
    assert_eq!(again.status(), StatusCode::OK);
    assert!(matches!(
        delivery(&app, &user).await,
        EmailDelivery::Bouncing { .. }
    ));
    assert_eq!(
        events(&db, &user).await,
        [("email_bouncing".to_string(), "postmark".to_string())]
    );
}

#[sqlx::test]
async fn an_unknown_address_is_accepted_and_ignored(db: PgPool) {
    let app = app(&db);

    let reply = deliver(&app, "nobody@example.test", "HardBounce", 3).await;

    assert_eq!(reply, ReportReply::Accepted(Handled::UnknownAddress));
    assert_eq!(reply.status(), StatusCode::OK);
}

#[sqlx::test]
async fn soft_bounces_and_other_reports_change_nothing(db: PgPool) {
    let app = app(&db);
    let user = active_user("soft@example.test", &db).await;

    for (n, kind) in ["SoftBounce", "Transient", "DnsError"]
        .into_iter()
        .enumerate()
    {
        let reply = deliver(&app, &user.email, kind, n as i64).await;
        assert_eq!(reply, ReportReply::Accepted(Handled::Ignored));
    }
    assert_eq!(
        post(&app, Some(&basic(USER, PASSWORD)), b"not json").await,
        ReportReply::BadPayload
    );
    assert_eq!(delivery(&app, &user).await, EmailDelivery::Ok);
    assert!(events(&db, &user).await.is_empty());
}

#[sqlx::test]
async fn a_report_for_an_address_the_account_no_longer_uses_changes_nothing(db: PgPool) {
    let app = app(&db);
    let user = active_user("moved@example.test", &db).await;
    sqlx::query!(
        "UPDATE users SET email = 'new-home@example.test' WHERE id = $1",
        user.id.get()
    )
    .execute(&db)
    .await
    .unwrap();

    let reply = deliver(&app, "moved@example.test", "HardBounce", 4).await;

    assert_eq!(reply, ReportReply::Accepted(Handled::UnknownAddress));
    assert_eq!(delivery(&app, &user).await, EmailDelivery::Ok);
}

#[sqlx::test]
async fn a_spam_complaint_replaces_a_bounce_but_not_the_other_way_round(db: PgPool) {
    let app = app(&db);
    let user = active_user("spam@example.test", &db).await;

    deliver(&app, &user.email, "HardBounce", 1).await;
    let spam = deliver(&app, &user.email, "SpamComplaint", 2).await;
    let bounce = deliver(&app, &user.email, "HardBounce", 3).await;

    assert_eq!(spam, ReportReply::Accepted(Handled::Marked));
    assert_eq!(bounce, ReportReply::Accepted(Handled::Unchanged));
    assert!(matches!(
        delivery(&app, &user).await,
        EmailDelivery::ReportedAsSpam { .. }
    ));
    let kinds: Vec<String> = events(&db, &user).await.into_iter().map(|e| e.0).collect();
    assert_eq!(kinds, ["email_bouncing", "email_reported_as_spam"]);
}

#[sqlx::test]
async fn while_marked_sign_in_alerts_stop_but_requested_links_are_still_sent(db: PgPool) {
    let app = app(&db);
    let env = app.env(None);
    let user = active_user("quiet-inbox@example.test", &db).await;
    deliver(&app, &user.email, "HardBounce", 1).await;

    recognize_device(&env, &user, None, SignInMethod::Password, FIREFOX)
        .await
        .unwrap();
    let input = RequestPasswordReset {
        email: user.email.clone(),
    };
    request_password_reset(&env, &input).await.unwrap().unwrap();
    let worker = Worker::new(app.clone(), vec![Handler::of::<PasswordResetJob>()]);
    while worker.run_next().await.unwrap() {}

    assert_eq!(
        emails_to(&db, &user.email, "New sign-in to your account").await,
        0
    );
    assert_eq!(emails_to(&db, &user.email, "Reset your password").await, 1);
}

#[sqlx::test]
async fn once_reactivated_sign_in_alerts_are_sent_again(db: PgPool) {
    let (base, _fake) = fake_postmark().await;
    let app = app_at(&base, true, &db);
    let env = app.env(None);
    let user = active_user("back@example.test", &db).await;
    deliver(&app, &user.email, "HardBounce", 1).await;

    reactivate_email(&env, &Caller::browser(user.clone()))
        .await
        .unwrap()
        .unwrap();
    recognize_device(&env, &user, None, SignInMethod::Password, FIREFOX)
        .await
        .unwrap();

    assert_eq!(
        emails_to(&db, &user.email, "New sign-in to your account").await,
        1
    );
}

#[sqlx::test]
async fn try_again_asks_postmark_with_the_bounce_id_and_clears_the_mark(db: PgPool) {
    let (base, fake) = fake_postmark().await;
    let app = app_at(&base, true, &db);
    let user = active_user("retry@example.test", &db).await;
    deliver(&app, &user.email, "HardBounce", 99).await;

    let done = reactivate_email(&app.env(None), &Caller::browser(user.clone()))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(done.email, user.email);
    assert_eq!(*fake.activated.lock().unwrap(), [99]);
    assert_eq!(delivery(&app, &user).await, EmailDelivery::Ok);
    let kinds: Vec<String> = events(&db, &user).await.into_iter().map(|e| e.0).collect();
    assert_eq!(kinds, ["email_bouncing", "email_reactivated"]);
}

#[sqlx::test]
async fn try_again_uses_the_latest_bounce_postmark_reported(db: PgPool) {
    let (base, fake) = fake_postmark().await;
    let app = app_at(&base, true, &db);
    let user = active_user("bounced-twice@example.test", &db).await;
    deliver(&app, &user.email, "HardBounce", 10).await;

    let again = deliver(&app, &user.email, "HardBounce", 11).await;
    reactivate_email(&app.env(None), &Caller::browser(user.clone()))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(again, ReportReply::Accepted(Handled::Unchanged));
    assert_eq!(*fake.activated.lock().unwrap(), [11]);
    let kinds: Vec<String> = events(&db, &user).await.into_iter().map(|e| e.0).collect();
    assert_eq!(kinds, ["email_bouncing", "email_reactivated"]);
}

fn problem_of(result: Result<Reactivated, ActionError<ReactivateProblem>>) -> ReactivateProblem {
    match result {
        Err(ActionError::Problem(problem)) => problem,
        other => panic!("expected a problem, got {other:?}"),
    }
}

#[sqlx::test]
async fn a_refusal_keeps_the_mark_and_try_again_is_limited_per_hour(db: PgPool) {
    let (base, fake) = fake_postmark().await;
    *fake.refuse.lock().unwrap() = true;
    let app = app_at(&base, true, &db);
    let user = active_user("limited@example.test", &db).await;
    let caller = Caller::browser(user.clone());
    deliver(&app, &user.email, "HardBounce", 5).await;

    for _ in 0..REACTIVATIONS_PER_ACCOUNT_PER_HOUR {
        let result = reactivate_email(&app.env(None), &caller).await.unwrap();
        assert_eq!(problem_of(result), ReactivateProblem::CouldNotReactivate);
    }
    let over = reactivate_email(&app.env(None), &caller).await.unwrap();

    assert_eq!(
        problem_of(over),
        ReactivateProblem::TooMany(TooManyAttempts)
    );
    assert_eq!(
        fake.activated.lock().unwrap().len(),
        REACTIVATIONS_PER_ACCOUNT_PER_HOUR as usize
    );
    assert!(matches!(
        delivery(&app, &user).await,
        EmailDelivery::Bouncing { .. }
    ));
}

#[sqlx::test]
async fn an_unreachable_postmark_keeps_the_mark(db: PgPool) {
    let app = app(&db);
    let user = active_user("down@example.test", &db).await;
    deliver(&app, &user.email, "HardBounce", 5).await;

    let result = reactivate_email(&app.env(None), &Caller::browser(user.clone()))
        .await
        .unwrap();

    assert_eq!(problem_of(result), ReactivateProblem::CouldNotReactivate);
    assert!(matches!(
        delivery(&app, &user).await,
        EmailDelivery::Bouncing { .. }
    ));
}

#[sqlx::test]
async fn a_spam_complaint_cannot_be_reactivated(db: PgPool) {
    let (base, fake) = fake_postmark().await;
    let app = app_at(&base, true, &db);
    let user = active_user("complained@example.test", &db).await;
    deliver(&app, &user.email, "SpamComplaint", 5).await;

    let result = reactivate_email(&app.env(None), &Caller::browser(user.clone()))
        .await
        .unwrap();

    assert_eq!(problem_of(result), ReactivateProblem::ReportedAsSpam);
    assert!(fake.activated.lock().unwrap().is_empty());
}

#[sqlx::test]
async fn a_new_email_address_clears_the_mark(db: PgPool) {
    let app = app(&db);
    let env = app.env(None);
    let user = active_user("changed@example.test", &db).await;
    deliver(&app, &user.email, "SpamComplaint", 5).await;

    let mut tx = db.begin().await.unwrap();
    follow_email_change(&env, user.id, &mut tx).await.unwrap();
    follow_email_change(&env, user.id, &mut tx).await.unwrap();
    tx.commit().await.unwrap();

    assert_eq!(delivery(&app, &user).await, EmailDelivery::Ok);
    let kinds: Vec<String> = events(&db, &user).await.into_iter().map(|e| e.0).collect();
    assert_eq!(kinds, ["email_reported_as_spam", "email_reactivated"]);
}

#[sqlx::test]
async fn the_export_says_whether_the_address_is_marked_why_and_since_when(db: PgPool) {
    let app = app(&db);
    let env = app.env(None);
    let user = active_user("exported@example.test", &db).await;
    let column = |dataset: &crate::data_export::Dataset, name: &str| -> String {
        let at = dataset.columns.iter().position(|c| *c == name).unwrap();
        dataset.rows[0][at].clone()
    };

    let clean = profile_export(&env, &user).await.unwrap();
    assert_eq!(column(&clean, "email_undeliverable"), "no");
    assert_eq!(column(&clean, "email_undeliverable_reason"), "");
    assert_eq!(column(&clean, "email_undeliverable_since"), "");

    deliver(&app, &user.email, "HardBounce", 5).await;
    let marked = profile_export(&env, &user).await.unwrap();
    assert_eq!(column(&marked, "email_undeliverable"), "yes");
    assert_eq!(column(&marked, "email_undeliverable_reason"), "bouncing");
    assert!(
        column(&marked, "email_undeliverable_since").starts_with("2026-01-15"),
        "{}",
        column(&marked, "email_undeliverable_since")
    );
}

#[test]
fn every_reply_has_its_status() {
    let statuses: Vec<u16> = [
        ReportReply::Accepted(Handled::Ignored),
        ReportReply::Unauthorized,
        ReportReply::BadPayload,
        ReportReply::NotConfigured,
    ]
    .map(|reply| reply.status().as_u16())
    .to_vec();
    assert_eq!(statuses, [200, 401, 400, 404]);
}
