use sqlx::PgPool;

use super::*;
use crate::env::App;
use crate::secret::PublicIdKind;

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

    let subjects = |email: &'static str| crate::state_machines::testing::subjects_to(email, &app);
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

#[sqlx::test]
async fn a_sign_up_needs_a_name_and_a_real_email_address(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let nameless = Register {
        name: "  ".to_string(),
        ..signing_up("someone@example.test", None)
    };

    let no_name = register(&env, &nameless).await.unwrap();
    let no_email = register(&env, &signing_up(" ", None)).await.unwrap();
    let bad_email = register(&env, &signing_up("not-an-email", None))
        .await
        .unwrap();

    assert_eq!(no_name, Err(RegisterProblem::MissingDetails));
    assert_eq!(no_email, Err(RegisterProblem::MissingDetails));
    assert_eq!(bad_email, Err(RegisterProblem::InvalidEmail));
    assert!(queued_kinds(&db).await.is_empty());
}

#[sqlx::test]
async fn sign_ups_are_limited_to_five_per_ip_every_ten_minutes(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env("203.0.113.9".parse().ok());
    for index in 0..5 {
        let email = format!("person-{index}@example.test");
        let accepted = register(&env, &signing_up(&email, None)).await.unwrap();
        assert_eq!(accepted, Ok(()));
    }

    let refused = register(&env, &signing_up("sixth@example.test", None))
        .await
        .unwrap();

    assert_eq!(refused, Err(RegisterProblem::TooManyAttempts));
    assert_eq!(queued_kinds(&db).await.len(), 5);
    let neighbour = app.env("203.0.113.10".parse().ok());
    let accepted = register(&neighbour, &signing_up("sixth@example.test", None)).await;
    assert_eq!(accepted.unwrap(), Ok(()));
}

async fn terms_rows(email: &str, db: &PgPool) -> Vec<(String, String, time::OffsetDateTime)> {
    sqlx::query!(
        r#"SELECT t.version::text AS "version!", t.kind, t.recorded_at FROM terms_records t JOIN users u ON u.id = t.user_id WHERE u.email = $1"#,
        email
    )
    .fetch_all(db)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.version, row.kind, row.recorded_at))
    .collect()
}

#[sqlx::test]
async fn a_new_account_agrees_to_the_terms_current_when_the_form_was_sent(db: PgPool) {
    let submitted = time::macros::datetime!(2026-11-29 09:00 UTC);
    let mut app = App::for_tests(db.clone());
    app.clock = crate::env::Clock::Fixed(submitted);
    register(&app.env(None), &signing_up("agrees@example.test", None))
        .await
        .unwrap()
        .unwrap();
    app.clock = crate::env::Clock::Fixed(submitted + time::Duration::minutes(5));

    finish_registrations(&app).await;

    assert_eq!(
        terms_rows("agrees@example.test", &db).await,
        [("2026-11-29".to_string(), "agreed".to_string(), submitted)]
    );
    let events = sqlx::query_scalar!(
        "SELECT e.detail FROM account_events e JOIN users u ON u.id = e.user_id WHERE u.email = 'agrees@example.test' AND e.kind = 'terms_agreed'"
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(events, [serde_json::json!({ "version": "2026-11-29" })]);
}

#[sqlx::test]
async fn registering_again_for_an_existing_address_changes_no_terms_record(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let waiting = crate::user::queries::query_insert_user(
        &crate::user::queries::NewUser {
            name: "Waiting",
            email: "waiting@example.test",
        },
        &db,
    )
    .await
    .unwrap()
    .unwrap();
    let active = crate::user::testing::active_user("active@example.test", &db).await;
    crate::terms::actions::note_terms_shown(&env, &crate::action::Caller::browser(active))
        .await
        .unwrap()
        .unwrap();
    let before = terms_rows("active@example.test", &db).await;

    for email in ["waiting@example.test", "active@example.test"] {
        register(&env, &signing_up(email, None))
            .await
            .unwrap()
            .unwrap();
        finish_registrations(&app).await;
    }

    assert!(terms_rows("waiting@example.test", &db).await.is_empty());
    assert_eq!(terms_rows("active@example.test", &db).await, before);
    let agreed = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM account_events WHERE kind = 'terms_agreed' AND user_id = $1"#,
        waiting.get()
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(agreed, 0);
}

async fn verification_payload(email: &str, db: &PgPool) -> Option<String> {
    sqlx::query_scalar!(
        "SELECT t.payload FROM user_tokens t JOIN users u ON u.id = t.user_id WHERE u.email = $1 AND t.purpose = 'email_verification'",
        email
    )
    .fetch_one(db)
    .await
    .unwrap()
}

#[sqlx::test]
async fn registering_again_for_a_pending_account_sends_a_fresh_link_without_the_handoff(
    db: PgPool,
) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let request = PublicIdKind::AuthorizationRequest.generate();
    let pending = "pending@example.test";
    register(&env, &signing_up(pending, None))
        .await
        .unwrap()
        .unwrap();
    finish_registrations(&app).await;

    for handoff in [
        Register {
            price: Some("price_pro".to_string()),
            ..signing_up(pending, None)
        },
        Register {
            authorize: Some(request.clone()),
            ..signing_up(pending, None)
        },
    ] {
        register(&env, &handoff).await.unwrap().unwrap();
        finish_registrations(&app).await;
        assert_eq!(verification_payload(pending, &db).await, None);
    }
    let new_account = Register {
        authorize: Some(request.clone()),
        ..signing_up("new@example.test", None)
    };
    register(&env, &new_account).await.unwrap().unwrap();
    finish_registrations(&app).await;

    let subjects = crate::state_machines::testing::subjects_to(pending, &app).await;
    assert_eq!(subjects, ["Confirm your email"; 3]);
    assert_eq!(
        verification_payload("new@example.test", &db).await,
        Some(request)
    );
}
