use std::path::{Path, PathBuf};
use std::sync::Arc;

use sqlx::PgPool;

use super::*;
use crate::auth::actions::{EmailChangeJob, PasswordResetJob, RegistrationJob, link_is_valid};
use crate::config::Config;
use crate::jobs::{Handler, Worker, take_queued};
use crate::terms::actions::TermsAgreement;
use crate::user::testing::active_user;

fn mail_dir() -> PathBuf {
    std::env::temp_dir().join(format!("link-mail-{}", random_base62(12)))
}

fn app_mailing_to(dir: &Path, db: &PgPool) -> App {
    let config = Config::from_lookup(|key| match key {
        "APP_BASE_URL" => Some("http://localhost".to_string()),
        "MAIL_TRANSPORT" => Some("file".to_string()),
        "MAIL_DIR" => Some(dir.display().to_string()),
        "APP_SECRET" => Some(crate::config::TEST_APP_SECRET.to_string()),
        _ => None,
    })
    .unwrap();
    App {
        config: Arc::new(config),
        ..App::for_tests(db.clone())
    }
}

fn sent(dir: &Path) -> Vec<Email> {
    let Ok(files) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = files.map(|file| file.unwrap().path()).collect();
    paths.sort();
    paths
        .iter()
        .map(|path| serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap())
        .collect()
}

fn token_in(email: &Email, purpose: TokenPurpose) -> String {
    let prefix = purpose.path("");
    let start = email.text.find(&prefix).unwrap() + prefix.len();
    email.text[start..]
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .collect()
}

async fn queue_one_link_of_each_purpose(app: &App) -> Arc<User> {
    let owner = active_user("owner@example.test", &app.db).await;
    let reset = PasswordResetJob {
        email: owner.email.clone(),
    };
    reset.run(app).await.unwrap();
    let sign_up = RegistrationJob {
        name: "Newcomer".to_string(),
        email: "newcomer@example.test".to_string(),
        time_zone: None,
        handoff: None,
        ip: None,
        terms: TermsAgreement::current(&app.env(None)),
    };
    sign_up.run(app).await.unwrap();
    let change = EmailChangeJob {
        user_id: owner.id,
        new_email: "moved@example.test".to_string(),
        session_version: owner.session_version,
    };
    change.run(app).await.unwrap();
    owner
}

fn link_job(user: &User, purpose: TokenPurpose) -> SendLinkEmail {
    SendLinkEmail {
        user_id: user.id,
        purpose,
        to: user.email.clone(),
        payload: None,
        session_version: user.session_version,
    }
}

async fn link_count(db: &PgPool) -> i64 {
    sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM user_tokens"#)
        .fetch_one(db)
        .await
        .unwrap()
}

#[sqlx::test]
async fn queued_jobs_never_hold_a_link(db: PgPool) {
    let app = App::for_tests(db.clone());

    queue_one_link_of_each_purpose(&app).await;

    let payloads = sqlx::query_scalar!(r#"SELECT payload::text AS "payload!" FROM jobs"#)
        .fetch_all(&db)
        .await
        .unwrap();
    assert_eq!(payloads.len(), 3);
    for purpose in TokenPurpose::ALL {
        let path = purpose.path("");
        assert!(
            payloads.iter().all(|payload| !payload.contains(&path)),
            "{path} in {payloads:?}"
        );
    }
}

#[sqlx::test]
async fn the_worker_mints_each_link_as_it_sends_and_the_link_works(db: PgPool) {
    let dir = mail_dir();
    let app = app_mailing_to(&dir, &db);
    queue_one_link_of_each_purpose(&app).await;

    let worker = Worker::new(app.clone(), vec![Handler::of::<SendLinkEmail>()]);
    while worker.run_next().await.unwrap() {}

    let emails = sent(&dir);
    let expected = [
        ("owner@example.test", TokenPurpose::PasswordReset),
        ("newcomer@example.test", TokenPurpose::EmailVerification),
        ("moved@example.test", TokenPurpose::EmailChange),
    ];
    assert_eq!(emails.len(), expected.len());
    for (email, (to, purpose)) in emails.iter().zip(expected) {
        assert_eq!(email.to, to);
        let token = token_in(email, purpose);
        assert!(
            link_is_valid(&app.env(None), purpose, &token)
                .await
                .unwrap()
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[sqlx::test]
async fn a_retried_send_mints_a_fresh_link_and_the_first_stops_working(db: PgPool) {
    let dir = mail_dir();
    let app = app_mailing_to(&dir, &db);
    let owner = active_user("retry@example.test", &db).await;
    let reset = PasswordResetJob {
        email: owner.email.clone(),
    };
    reset.run(&app).await.unwrap();
    let job = take_queued::<SendLinkEmail>(&db).await.remove(0);

    job.clone().run(&app).await.unwrap();
    job.run(&app).await.unwrap();

    let emails = sent(&dir);
    let reset_link = TokenPurpose::PasswordReset;
    let tokens: Vec<String> = emails.iter().map(|e| token_in(e, reset_link)).collect();
    let env = app.env(None);
    assert!(!link_is_valid(&env, reset_link, &tokens[0]).await.unwrap());
    assert!(link_is_valid(&env, reset_link, &tokens[1]).await.unwrap());
    std::fs::remove_dir_all(dir).unwrap();
}

#[sqlx::test]
async fn a_link_queued_before_a_sign_out_everywhere_or_a_disable_is_never_minted(db: PgPool) {
    let dir = mail_dir();
    let app = app_mailing_to(&dir, &db);
    let owner = queue_one_link_of_each_purpose(&app).await;
    sqlx::query!(
        "UPDATE users SET session_version = session_version + 1 WHERE id = $1",
        owner.id.get()
    )
    .execute(&db)
    .await
    .unwrap();
    let newcomer = crate::user::queries::query_get_user_by_email("newcomer@example.test", &db)
        .await
        .unwrap()
        .unwrap();
    let now = app.clock.now();
    crate::user::queries::query_disable_user(newcomer.id, now, &db)
        .await
        .unwrap();

    for job in take_queued::<SendLinkEmail>(&db).await {
        job.run(&app).await.unwrap();
    }

    assert!(sent(&dir).is_empty());
    assert_eq!(link_count(&db).await, 0);
}

#[sqlx::test]
async fn a_link_whose_purpose_no_longer_fits_the_account_is_never_minted(db: PgPool) {
    let dir = mail_dir();
    let app = app_mailing_to(&dir, &db);
    let active = active_user("active@example.test", &db).await;
    let new_user = crate::user::queries::NewUser {
        name: "Waiting",
        email: "waiting@example.test",
    };
    let waiting_id = crate::user::queries::query_insert_user(&new_user, &db)
        .await
        .unwrap()
        .unwrap();
    let waiting = query_get_user_by_id(waiting_id, &db)
        .await
        .unwrap()
        .unwrap();
    let mismatches = [
        link_job(&active, TokenPurpose::EmailVerification),
        link_job(&waiting, TokenPurpose::PasswordReset),
        link_job(&waiting, TokenPurpose::EmailChange),
    ];

    for job in mismatches {
        job.run(&app).await.unwrap();
    }

    assert!(sent(&dir).is_empty());
    assert_eq!(link_count(&db).await, 0);
}
