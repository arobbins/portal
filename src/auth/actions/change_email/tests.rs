use sqlx::PgPool;

use super::*;
use crate::action::{ActionError, Denied};
use crate::api::scope::ApiScope;
use crate::auth::actions::confirm_email::PendingEmailChange;
use crate::auth::actions::{ConfirmEmailProblem, confirm_email_change, pending_email_change};
use crate::auth::password::CurrentPasswordProblem;
use crate::auth::queries::{NewUserToken, query_delete_user_tokens, query_insert_user_token};
use crate::auth::reauth::{PasskeyProof, ReauthProblem};
use crate::devices::lifecycle::{SignInMethod, keep_device, load_device, start_device};
use crate::ids::{ApiTokenId, UserId};
use crate::secret::hash_secret;
use crate::user::queries::query_lock_user;
use crate::user::testing::{TEST_PASSWORD, active_user};

const NEW_EMAIL: &str = "new@example.test";
const RAW_TOKEN: &str = "a-raw-email-change-token";

fn change_to(new_email: &str, current_password: &str) -> ChangeEmail {
    ChangeEmail {
        new_email: new_email.to_string(),
        current_password: current_password.to_string(),
    }
}

async fn insert_link(user_id: UserId, new_email: &str, db: &PgPool) {
    let token = NewUserToken {
        user_id,
        purpose: TokenPurpose::EmailChange,
        token_hash: &hash_secret(RAW_TOKEN),
        payload: Some(new_email),
        expires_at: time::OffsetDateTime::now_utc() + time::Duration::hours(1),
    };
    query_insert_user_token(&token, db).await.unwrap();
}

async fn jobs(db: &PgPool) -> Vec<(String, serde_json::Value)> {
    sqlx::query!("SELECT kind, payload FROM jobs ORDER BY id")
        .fetch_all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|row| (row.kind, row.payload))
        .collect()
}

async fn events(user_id: UserId, db: &PgPool) -> Vec<String> {
    sqlx::query_scalar!(
        "SELECT kind FROM account_events WHERE user_id = $1 ORDER BY id",
        user_id.get()
    )
    .fetch_all(db)
    .await
    .unwrap()
}

async fn channels(user_id: UserId, db: &PgPool) -> Vec<String> {
    sqlx::query_scalar("SELECT channel FROM account_events WHERE user_id = $1 ORDER BY id")
        .bind(user_id.get())
        .fetch_all(db)
        .await
        .unwrap()
}

async fn email_of(user_id: UserId, db: &PgPool) -> String {
    sqlx::query_scalar!("SELECT email FROM users WHERE id = $1", user_id.get())
        .fetch_one(db)
        .await
        .unwrap()
}

#[sqlx::test]
async fn an_api_token_can_never_change_the_email(db: PgPool) {
    let user = active_user("token@example.test", &db).await;
    let app = App::for_tests(db.clone());
    let caller = Caller::api_token(user.clone(), ApiTokenId::new(1), ApiScope::ALL.to_vec());

    let outcome = request_email_change(
        &app.env(None),
        &caller,
        &change_to(NEW_EMAIL, TEST_PASSWORD),
        None,
    )
    .await
    .unwrap();

    assert_eq!(outcome, Err(ActionError::Denied(Denied::BrowserOnly)));
    assert!(jobs(&db).await.is_empty());
    assert!(events(user.id, &db).await.is_empty());
}

#[sqlx::test]
async fn a_request_needs_the_current_password_and_a_new_valid_address(db: PgPool) {
    let user = active_user("checks@example.test", &db).await;
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let caller = Caller::browser(user.clone());
    let cases = [
        (
            change_to("not-an-email", TEST_PASSWORD),
            ChangeEmailProblem::InvalidEmail,
        ),
        (
            change_to(" Checks@Example.test ", TEST_PASSWORD),
            ChangeEmailProblem::SameEmail,
        ),
        (
            change_to(NEW_EMAIL, "not-my-password"),
            ChangeEmailProblem::Reauth(ReauthProblem::Password(CurrentPasswordProblem::Wrong)),
        ),
    ];

    for (input, problem) in cases {
        let outcome = request_email_change(&env, &caller, &input, None)
            .await
            .unwrap();
        assert_eq!(outcome, Err(ActionError::Problem(problem)));
    }
    assert!(jobs(&db).await.is_empty());
    assert!(events(user.id, &db).await.is_empty());
}

#[sqlx::test]
async fn a_request_queues_the_link_and_is_logged_without_changing_the_email(db: PgPool) {
    let user = active_user("before@example.test", &db).await;
    let app = App::for_tests(db.clone());
    let caller = Caller::browser(user.clone());

    request_email_change(
        &app.env(None),
        &caller,
        &change_to(" New@Example.test ", TEST_PASSWORD),
        None,
    )
    .await
    .unwrap()
    .unwrap();

    assert_eq!(
        jobs(&db).await,
        vec![(
            EmailChangeJob::KIND.to_string(),
            json!({ "user_id": user.id, "new_email": NEW_EMAIL, "session_version": user.session_version })
        )]
    );
    assert_eq!(events(user.id, &db).await, vec!["email_change_requested"]);
    assert_eq!(email_of(user.id, &db).await, "before@example.test");
}

#[sqlx::test]
async fn the_job_sends_a_link_to_a_free_address(db: PgPool) {
    let user = active_user("job@example.test", &db).await;
    let app = App::for_tests(db.clone());
    let job = EmailChangeJob {
        user_id: user.id,
        new_email: NEW_EMAIL.to_string(),
        session_version: user.session_version,
    };

    job.run(&app).await.unwrap();
    crate::auth::links::send_link_emails(&app).await;

    let link =
        sqlx::query!(r#"SELECT user_id AS "user_id: UserId", payload FROM user_tokens WHERE purpose = 'email_change'"#)
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(
        (link.user_id, link.payload.as_deref()),
        (user.id, Some(NEW_EMAIL))
    );
    let sent = jobs(&db).await;
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].1["to"], NEW_EMAIL);
    assert_eq!(sent[0].1["subject"], "Confirm your new email");
}

#[sqlx::test]
async fn the_job_only_warns_an_address_that_already_has_an_account(db: PgPool) {
    let user = active_user("mine@example.test", &db).await;
    active_user(NEW_EMAIL, &db).await;
    let app = App::for_tests(db.clone());
    let job = EmailChangeJob {
        user_id: user.id,
        new_email: NEW_EMAIL.to_string(),
        session_version: user.session_version,
    };

    job.run(&app).await.unwrap();

    let links = sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM user_tokens"#)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(links, 0);
    let sent = jobs(&db).await;
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].1["subject"], "This email already has an account");
}

#[sqlx::test]
async fn confirming_switches_the_email_once_and_tells_the_old_address(db: PgPool) {
    let user = active_user("old@example.test", &db).await;
    insert_link(user.id, NEW_EMAIL, &db).await;
    let app = App::for_tests(db.clone());
    let env = app.env(None);

    assert_eq!(
        pending_email_change(&env, RAW_TOKEN).await.unwrap(),
        Some(PendingEmailChange {
            user_id: user.id,
            new_email: NEW_EMAIL.to_string(),
        })
    );
    assert_eq!(email_of(user.id, &db).await, "old@example.test");
    let changed = confirm_email_change(&env, RAW_TOKEN, None)
        .await
        .unwrap()
        .unwrap();

    assert_eq!(changed.email, NEW_EMAIL);
    assert_eq!(changed.session_version, user.session_version + 1);
    assert_eq!(email_of(user.id, &db).await, NEW_EMAIL);
    assert_eq!(events(user.id, &db).await, vec!["email_changed"]);
    assert_eq!(channels(user.id, &db).await, vec!["email_link"]);
    let sent = jobs(&db).await;
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].1["to"], "old@example.test");
    assert_eq!(sent[0].1["subject"], "Your email was changed");
    assert_eq!(
        confirm_email_change(&env, RAW_TOKEN, None)
            .await
            .unwrap()
            .err(),
        Some(ConfirmEmailProblem::ExpiredLink)
    );
    assert_eq!(pending_email_change(&env, RAW_TOKEN).await.unwrap(), None);
}

#[sqlx::test]
async fn confirming_deletes_every_other_device_so_none_can_be_revived(db: PgPool) {
    let user = active_user("devices@example.test", &db).await;
    insert_link(user.id, NEW_EMAIL, &db).await;
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let here = start_device(&env, &user, "", SignInMethod::Password)
        .await
        .unwrap();
    let stolen = start_device(&env, &user, "", SignInMethod::Password)
        .await
        .unwrap();

    let changed = confirm_email_change(&env, RAW_TOKEN, Some(&here))
        .await
        .unwrap()
        .unwrap();

    let version = user.session_version;
    assert!(!keep_device(&app, &stolen, version, &changed).await.unwrap());
    assert!(keep_device(&app, &here, version, &changed).await.unwrap());
    assert!(load_device(&app, user.id, &here).await.unwrap().is_some());
    assert!(load_device(&app, user.id, &stolen).await.unwrap().is_none());
}

#[sqlx::test]
async fn confirming_from_another_accounts_browser_signs_out_every_device_of_the_link_account(
    db: PgPool,
) {
    let user = active_user("linked@example.test", &db).await;
    let other = active_user("visitor@example.test", &db).await;
    insert_link(user.id, NEW_EMAIL, &db).await;
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let first = start_device(&env, &user, "", SignInMethod::Password)
        .await
        .unwrap();
    let second = start_device(&env, &user, "", SignInMethod::Password)
        .await
        .unwrap();
    let visitor = start_device(&env, &other, "", SignInMethod::Password)
        .await
        .unwrap();

    let changed = confirm_email_change(&env, RAW_TOKEN, Some(&visitor))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(changed.id, user.id);
    assert_eq!(email_of(user.id, &db).await, NEW_EMAIL);
    assert_eq!(email_of(other.id, &db).await, "visitor@example.test");
    assert!(load_device(&app, user.id, &first).await.unwrap().is_none());
    assert!(load_device(&app, user.id, &second).await.unwrap().is_none());
    assert!(
        load_device(&app, user.id, &visitor)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        load_device(&app, other.id, &visitor)
            .await
            .unwrap()
            .is_some()
    );
}

#[sqlx::test]
async fn a_queued_link_is_dropped_once_the_session_version_moves_on(db: PgPool) {
    let user = active_user("raced@example.test", &db).await;
    let app = App::for_tests(db.clone());
    let queued = EmailChangeJob {
        user_id: user.id,
        new_email: NEW_EMAIL.to_string(),
        session_version: user.session_version,
    };
    let hash = crate::auth::password::hash_password("a-reset-password")
        .await
        .unwrap();
    crate::user::queries::query_update_password(user.id, &hash, &db)
        .await
        .unwrap()
        .unwrap();

    queued.run(&app).await.unwrap();

    assert!(jobs(&db).await.is_empty());
}

#[sqlx::test]
async fn confirming_an_address_taken_in_the_meantime_changes_nothing(db: PgPool) {
    let user = active_user("first@example.test", &db).await;
    insert_link(user.id, NEW_EMAIL, &db).await;
    active_user(NEW_EMAIL, &db).await;
    let app = App::for_tests(db.clone());

    let outcome = confirm_email_change(&app.env(None), RAW_TOKEN, None)
        .await
        .unwrap();

    assert_eq!(outcome.err(), Some(ConfirmEmailProblem::EmailTaken));
    assert_eq!(email_of(user.id, &db).await, "first@example.test");
    assert!(events(user.id, &db).await.is_empty());
    assert!(jobs(&db).await.is_empty());
}

#[test]
fn the_request_schema_is_strict() {
    let schema = serde_json::to_value(schemars::schema_for!(ChangeEmail)).unwrap();

    assert_eq!(schema["required"], json!(["new_email"]));
    assert_eq!(schema["additionalProperties"], json!(false));
}

#[test]
fn every_problem_names_a_real_field() {
    let fields = [NEW_EMAIL_FIELD, "current_password"];
    for problem in [
        ChangeEmailProblem::InvalidEmail,
        ChangeEmailProblem::SameEmail,
        ChangeEmailProblem::Reauth(ReauthProblem::Password(CurrentPasswordProblem::Wrong)),
    ] {
        assert!(fields.contains(&problem.field().unwrap()));
    }
}

#[sqlx::test]
async fn changing_or_resetting_the_password_cancels_a_pending_email_change(db: PgPool) {
    use crate::auth::actions::{
        ChangePassword, NewPassword, change_password, set_password_from_link,
    };

    let changer = active_user("changer@example.test", &db).await;
    insert_link(changer.id, NEW_EMAIL, &db).await;
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let new_password = "a-brand-new-password".to_string();
    let input = ChangePassword {
        current_password: TEST_PASSWORD.to_string(),
        password: new_password.clone(),
        confirm_password: new_password.clone(),
    };
    change_password(&env, &Caller::browser(changer), &input)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(pending_email_change(&env, RAW_TOKEN).await.unwrap(), None);

    let resetter = active_user("resetter@example.test", &db).await;
    insert_link(resetter.id, NEW_EMAIL, &db).await;
    let reset = NewUserToken {
        user_id: resetter.id,
        purpose: TokenPurpose::PasswordReset,
        token_hash: &hash_secret("a-raw-reset-token"),
        payload: None,
        expires_at: time::OffsetDateTime::now_utc() + time::Duration::hours(1),
    };
    query_insert_user_token(&reset, &db).await.unwrap();
    let chosen = NewPassword {
        password: new_password.clone(),
        confirm_password: new_password,
        code: String::new(),
        remove_passkeys: false,
    };
    set_password_from_link(
        &env,
        TokenPurpose::PasswordReset,
        "a-raw-reset-token",
        &chosen,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(pending_email_change(&env, RAW_TOKEN).await.unwrap(), None);
}

#[sqlx::test]
async fn a_passkey_confirmation_stands_in_for_the_password(db: PgPool) {
    let user = active_user("passkey@example.test", &db).await;
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let caller = Caller::browser(user.clone());
    let mine = Some(PasskeyProof::for_tests(user.id));
    let someone_elses = Some(PasskeyProof::for_tests(UserId::new(user.id.get() + 1)));

    let refused = request_email_change(&env, &caller, &change_to(NEW_EMAIL, ""), someone_elses)
        .await
        .unwrap();
    assert_eq!(
        refused,
        Err(ActionError::Problem(ChangeEmailProblem::Reauth(
            ReauthProblem::Missing
        )))
    );
    request_email_change(&env, &caller, &change_to(NEW_EMAIL, ""), mine)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(events(user.id, &db).await, vec!["email_change_requested"]);
}

#[sqlx::test]
async fn a_disabled_accounts_links_and_queued_jobs_do_nothing(db: PgPool) {
    let user = active_user("frozen@example.test", &db).await;
    insert_link(user.id, NEW_EMAIL, &db).await;
    sqlx::query!(
        "UPDATE users SET disabled_at = now() WHERE id = $1",
        user.id.get()
    )
    .execute(&db)
    .await
    .unwrap();
    let app = App::for_tests(db.clone());
    let env = app.env(None);

    assert_eq!(pending_email_change(&env, RAW_TOKEN).await.unwrap(), None);
    let confirmed = confirm_email_change(&env, RAW_TOKEN, None).await.unwrap();
    assert!(matches!(confirmed, Err(ConfirmEmailProblem::ExpiredLink)));
    let job = EmailChangeJob {
        user_id: user.id,
        new_email: "another@example.test".to_string(),
        session_version: user.session_version,
    };
    job.run(&app).await.unwrap();
    assert!(jobs(&db).await.is_empty());
}

#[sqlx::test]
async fn a_confirmation_waits_for_a_reset_holding_the_account(db: PgPool) {
    let user = active_user("racing-links@example.test", &db).await;
    insert_link(user.id, NEW_EMAIL, &db).await;
    let app = App::for_tests(db.clone());
    let mut reset = db.begin().await.unwrap();
    assert!(query_lock_user(user.id, &mut *reset).await.unwrap());

    let confirming = {
        let app = app.clone();
        tokio::spawn(async move { confirm_email_change(&app.env(None), RAW_TOKEN, None).await })
    };
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(!confirming.is_finished());
    query_delete_user_tokens(user.id, TokenPurpose::EmailChange, &mut *reset)
        .await
        .unwrap();
    reset.commit().await.unwrap();

    let confirmed = confirming.await.unwrap().unwrap();
    assert_eq!(confirmed.err(), Some(ConfirmEmailProblem::ExpiredLink));
    assert_eq!(email_of(user.id, &db).await, "racing-links@example.test");
}

#[sqlx::test]
async fn email_changes_share_the_per_ip_limit_on_email_requests(db: PgPool) {
    let user = active_user("eager@example.test", &db).await;
    let app = App::for_tests(db.clone());
    let env = app.env("203.0.113.4".parse().ok());
    let caller = Caller::browser(user.clone());
    let input = change_to(NEW_EMAIL, TEST_PASSWORD);
    while env.limits().allow_email_request(env.ip).await.unwrap() {}

    let outcome = request_email_change(&env, &caller, &input, None)
        .await
        .unwrap();

    assert_eq!(
        outcome,
        Err(ActionError::Problem(ChangeEmailProblem::TooManyAttempts))
    );
    assert!(jobs(&db).await.is_empty());
    let elsewhere = app.env("203.0.113.5".parse().ok());
    let outcome = request_email_change(&elsewhere, &caller, &input, None)
        .await
        .unwrap();
    assert_eq!(outcome, Ok(()));
}

#[sqlx::test]
async fn a_request_never_needs_two_database_connections_at_once(db: PgPool) {
    let user = active_user("one-connection@example.test", &db).await;
    let app = App::for_tests(crate::env::one_connection_pool(&db).await);

    let outcome = request_email_change(
        &app.env(None),
        &Caller::browser(user.clone()),
        &change_to(NEW_EMAIL, TEST_PASSWORD),
        None,
    )
    .await
    .unwrap();

    assert_eq!(outcome, Ok(()));
}
