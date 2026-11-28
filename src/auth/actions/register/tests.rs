use sqlx::PgPool;

use super::*;
use crate::env::App;

async fn stored_zone(email: &str, db: &PgPool) -> Option<String> {
    sqlx::query_scalar!("SELECT time_zone FROM users WHERE email = $1", email)
        .fetch_one(db)
        .await
        .unwrap()
}

fn signing_up(email: &str, time_zone: Option<&str>) -> Register {
    Register {
        price: None,
        authorize: None,
        name: "Zoned".to_string(),
        email: email.to_string(),
        time_zone: time_zone.map(str::to_string),
    }
}

#[sqlx::test]
async fn the_browser_time_zone_is_kept_when_it_is_a_real_zone(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);

    register(
        &env,
        &signing_up("london@example.test", Some("Europe/London")),
    )
    .await
    .unwrap()
    .unwrap();
    register(
        &env,
        &signing_up("nowhere@example.test", Some("Mars/Olympus")),
    )
    .await
    .unwrap()
    .unwrap();
    register(&env, &signing_up("none@example.test", None))
        .await
        .unwrap()
        .unwrap();
    finish_registrations(&app).await;

    assert_eq!(
        stored_zone("london@example.test", &db).await.as_deref(),
        Some("Europe/London")
    );
    assert_eq!(stored_zone("nowhere@example.test", &db).await, None);
    assert_eq!(stored_zone("none@example.test", &db).await, None);
}

async fn queued_kinds(db: &PgPool) -> Vec<String> {
    sqlx::query_scalar!("SELECT kind FROM jobs ORDER BY id")
        .fetch_all(db)
        .await
        .unwrap()
}

#[sqlx::test]
async fn every_registration_is_one_job_whatever_the_account(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env("203.0.113.9".parse().ok());
    crate::user::testing::active_user("active@example.test", &db).await;
    let disabled = crate::user::testing::active_user("disabled@example.test", &db).await;
    crate::user::queries::query_disable_user(disabled.id, time::OffsetDateTime::now_utc(), &db)
        .await
        .unwrap();
    let emails = [
        "new@example.test",
        "active@example.test",
        "disabled@example.test",
    ];

    for email in emails {
        register(&env, &signing_up(email, Some("Europe/London")))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(queued_kinds(&db).await, [RegistrationJob::KIND]);
        sqlx::query!("DELETE FROM jobs").execute(&db).await.unwrap();
    }
    let created = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM users WHERE email = 'new@example.test'"#
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(created, 0);
}

#[sqlx::test]
async fn the_registration_job_creates_or_reminds_by_account_state(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env("203.0.113.9".parse().ok());
    crate::user::testing::active_user("active@example.test", &db).await;
    let disabled = crate::user::testing::active_user("disabled@example.test", &db).await;
    crate::user::queries::query_disable_user(disabled.id, time::OffsetDateTime::now_utc(), &db)
        .await
        .unwrap();
    for email in [
        "new@example.test",
        "new@example.test",
        "active@example.test",
        "disabled@example.test",
    ] {
        register(&env, &signing_up(email, None))
            .await
            .unwrap()
            .unwrap();
        finish_registrations(&app).await;
    }

    let subjects = |email: &'static str| crate::state_machines::testing::subjects_to(email, &db);
    assert_eq!(subjects("new@example.test").await.len(), 2);
    assert_eq!(
        subjects("active@example.test").await,
        ["You already have an account"]
    );
    assert!(subjects("disabled@example.test").await.is_empty());
    let ip = sqlx::query_scalar!(
        r#"SELECT e.ip::text AS "ip!" FROM account_events e JOIN users u ON u.id = e.user_id WHERE u.email = 'new@example.test' AND e.kind = 'account_created'"#
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(ip.starts_with("203.0.113.9"));
}
