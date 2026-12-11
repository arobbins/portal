use sqlx::PgPool;
use uuid::Uuid;

use super::*;
use crate::env::{App, Clock};
use crate::passkeys::actions::registration::{
    StartRegistration, finish_passkey_registration, start_passkey_registration,
};
use crate::passkeys::testing::{Authenticator, a_credential, credential_naming, session};
use crate::user::testing::{TEST_PASSWORD, active_user};
use webauthn_rs::prelude::DiscoverableAuthentication;

const STARTS_PER_IP_PER_MINUTE: usize = 30;

fn pressing_the_button() -> StartSignIn {
    StartSignIn { conditional: false }
}

#[sqlx::test]
async fn starting_a_sign_in_hands_out_a_challenge_and_remembers_it(db: PgPool) {
    let app = App::for_tests(db);
    let env = app.env(None);
    let session = session();
    let autofill = StartSignIn { conditional: true };

    let modal = start_passkey_sign_in(&env, &session, &pressing_the_button())
        .await
        .unwrap()
        .unwrap();
    let conditional = start_passkey_sign_in(&env, &session, &autofill)
        .await
        .unwrap()
        .unwrap();

    assert_eq!(modal["origin"], app.config.origin());
    assert_eq!(modal["options"]["publicKey"]["rpId"], "localhost");
    assert!(modal["options"]["publicKey"]["challenge"].is_string());
    assert!(modal["options"]["mediation"].is_null());
    assert_eq!(conditional["options"]["mediation"], "conditional");
    assert!(
        take_ceremony::<DiscoverableAuthentication>(&session, AUTHENTICATION_STATE, env.now())
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        take_ceremony::<DiscoverableAuthentication>(&session, AUTHENTICATION_STATE, env.now())
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test]
async fn starting_a_sign_in_is_limited_per_ip(db: PgPool) {
    let app = App::for_tests(db);
    let env = app.env("203.0.113.20".parse().ok());
    let session = session();
    for _ in 0..STARTS_PER_IP_PER_MINUTE {
        let started = start_passkey_sign_in(&env, &session, &pressing_the_button()).await;
        assert!(started.unwrap().is_ok());
    }

    let refused = start_passkey_sign_in(&env, &session, &pressing_the_button())
        .await
        .unwrap();

    assert_eq!(refused, Err(TooManyAttempts));
    let neighbour = app.env("203.0.113.21".parse().ok());
    let started = start_passkey_sign_in(&neighbour, &session, &pressing_the_button()).await;
    assert!(started.unwrap().is_ok());
}

#[sqlx::test]
async fn finishing_without_a_started_request_signs_nobody_in(db: PgPool) {
    let app = App::for_tests(db);
    let env = app.env(None);

    let outcome = finish_passkey_sign_in(&env, &session(), &a_credential())
        .await
        .unwrap();

    assert_eq!(
        outcome.unwrap_err(),
        PasskeySignInProblem::Ceremony(CeremonyProblem::Expired)
    );
}

#[sqlx::test]
async fn a_started_request_expires_after_ten_minutes(db: PgPool) {
    let app = App::for_tests(db);
    let env = app.env(None);
    let session = session();
    start_passkey_sign_in(&env, &session, &pressing_the_button())
        .await
        .unwrap()
        .unwrap();
    let later = App {
        clock: Clock::Fixed(env.now() + time::Duration::minutes(11)),
        ..app.clone()
    };

    let outcome = finish_passkey_sign_in(&later.env(None), &session, &a_credential())
        .await
        .unwrap();

    assert_eq!(
        outcome.unwrap_err(),
        PasskeySignInProblem::Ceremony(CeremonyProblem::Expired)
    );
}

#[sqlx::test]
async fn a_response_that_names_no_account_is_not_verified_and_uses_up_the_request(db: PgPool) {
    let app = App::for_tests(db);
    let env = app.env(None);
    let session = session();
    start_passkey_sign_in(&env, &session, &pressing_the_button())
        .await
        .unwrap()
        .unwrap();

    let first = finish_passkey_sign_in(&env, &session, &a_credential())
        .await
        .unwrap();
    let again = finish_passkey_sign_in(&env, &session, &a_credential())
        .await
        .unwrap();

    assert_eq!(
        first.unwrap_err(),
        PasskeySignInProblem::Ceremony(CeremonyProblem::NotVerified)
    );
    assert_eq!(
        again.unwrap_err(),
        PasskeySignInProblem::Ceremony(CeremonyProblem::Expired)
    );
}

#[sqlx::test]
async fn a_passkey_the_site_no_longer_knows_is_reported_as_unknown(db: PgPool) {
    let user = active_user("holder@example.test", &db).await;
    let app = App::for_tests(db);
    let env = app.env(None);
    let session = session();

    for handle in [Uuid::new_v4(), user.webauthn_id] {
        start_passkey_sign_in(&env, &session, &pressing_the_button())
            .await
            .unwrap()
            .unwrap();
        let credential = credential_naming(Some(handle));
        let outcome = finish_passkey_sign_in(&env, &session, &credential)
            .await
            .unwrap();
        assert_eq!(outcome.unwrap_err(), PasskeySignInProblem::UnknownPasskey);
    }
}

#[sqlx::test]
async fn finishing_shares_the_per_ip_password_limit_and_keeps_the_request(db: PgPool) {
    let app = App::for_tests(db);
    let env = app.env("203.0.113.22".parse().ok());
    let session = session();
    start_passkey_sign_in(&env, &session, &pressing_the_button())
        .await
        .unwrap()
        .unwrap();
    while env
        .limits()
        .allow_password_submission(env.ip)
        .await
        .unwrap()
    {}

    let outcome = finish_passkey_sign_in(&env, &session, &a_credential())
        .await
        .unwrap();

    assert_eq!(outcome.unwrap_err(), PasskeySignInProblem::TooManyAttempts);
    assert!(
        take_ceremony::<DiscoverableAuthentication>(&session, AUTHENTICATION_STATE, env.now())
            .await
            .unwrap()
            .is_some()
    );
}

#[sqlx::test]
async fn a_verified_passkey_signs_in_an_active_account_but_not_a_disabled_one(db: PgPool) {
    let user = active_user("holder@example.test", &db).await;
    assert_eq!(may_sign_in(&user), Ok(()));

    crate::user::queries::query_disable_user(user.id, time::OffsetDateTime::now_utc(), &db)
        .await
        .unwrap();
    let disabled = crate::user::queries::query_get_user_by_id(user.id, &db)
        .await
        .unwrap()
        .unwrap();

    assert_eq!(may_sign_in(&disabled), Err(PasskeySignInProblem::Disabled));
}

#[sqlx::test]
async fn a_registered_passkey_signs_its_owner_in_until_the_account_is_disabled(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let user = active_user("holder@example.test", &db).await;
    let caller = crate::action::Caller::browser(user.clone());
    let session = session();
    let authenticator = Authenticator::new();
    let with_password = StartRegistration {
        current_password: Some(TEST_PASSWORD.to_string()),
    };
    let adding = start_passkey_registration(&env, &session, &caller, &with_password).await;
    let created = authenticator.create(&adding.unwrap().unwrap());
    finish_passkey_registration(&env, &session, &caller, &created)
        .await
        .unwrap()
        .unwrap();
    let sign_in = async || {
        let started = start_passkey_sign_in(&env, &session, &pressing_the_button()).await;
        let assertion = authenticator.assert(&started.unwrap().unwrap(), user.webauthn_id);
        finish_passkey_sign_in(&env, &session, &assertion)
            .await
            .unwrap()
    };

    assert_eq!(sign_in().await.unwrap().id, user.id);

    crate::user::queries::query_disable_user(user.id, env.now(), &db)
        .await
        .unwrap();
    assert_eq!(sign_in().await.unwrap_err(), PasskeySignInProblem::Disabled);
}

#[sqlx::test]
async fn a_passkey_sign_in_is_stamped_with_the_app_clock(db: PgPool) {
    let at = time::macros::datetime!(2031-03-04 05:06:07 UTC);
    let app = App {
        clock: Clock::Fixed(at),
        ..App::for_tests(db.clone())
    };
    let env = app.env(None);
    let user = active_user("stamped@example.test", &db).await;
    let caller = crate::action::Caller::browser(user.clone());
    let session = session();
    let authenticator = Authenticator::new();
    let with_password = StartRegistration {
        current_password: Some(TEST_PASSWORD.to_string()),
    };
    let adding = start_passkey_registration(&env, &session, &caller, &with_password).await;
    let created = authenticator.create(&adding.unwrap().unwrap());
    finish_passkey_registration(&env, &session, &caller, &created)
        .await
        .unwrap()
        .unwrap();
    let started = start_passkey_sign_in(&env, &session, &pressing_the_button()).await;
    let assertion = authenticator.assert(&started.unwrap().unwrap(), user.webauthn_id);

    finish_passkey_sign_in(&env, &session, &assertion)
        .await
        .unwrap()
        .unwrap();

    let passkeys = crate::passkeys::queries::query_list_passkeys(user.id, &db)
        .await
        .unwrap();
    assert_eq!(passkeys[0].last_used_at, Some(at));
}

#[sqlx::test]
async fn a_passkey_removed_by_a_password_reset_no_longer_signs_in(db: PgPool) {
    use crate::auth::actions::{NewPassword, set_password_from_link};
    use crate::auth::token_purpose::TokenPurpose;

    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let user = active_user("reset-holder@example.test", &db).await;
    let caller = crate::action::Caller::browser(user.clone());
    let session = session();
    let authenticator = Authenticator::new();
    let with_password = StartRegistration {
        current_password: Some(TEST_PASSWORD.to_string()),
    };
    let adding = start_passkey_registration(&env, &session, &caller, &with_password).await;
    let created = authenticator.create(&adding.unwrap().unwrap());
    finish_passkey_registration(&env, &session, &caller, &created)
        .await
        .unwrap()
        .unwrap();
    sqlx::query(
        "INSERT INTO user_tokens (user_id, purpose, token_hash, expires_at) VALUES ($1, $2, $3, $4)",
    )
    .bind(user.id.get())
    .bind(TokenPurpose::PasswordReset.as_str())
    .bind(crate::secret::hash_secret("a-reset-link"))
    .bind(env.now() + time::Duration::hours(1))
    .execute(&db)
    .await
    .unwrap();
    let input = NewPassword {
        password: "a-brand-new-password".to_string(),
        confirm_password: "a-brand-new-password".to_string(),
        code: String::new(),
        remove_passkeys: true,
    };

    set_password_from_link(&env, TokenPurpose::PasswordReset, "a-reset-link", &input)
        .await
        .unwrap()
        .unwrap();

    let started = start_passkey_sign_in(&env, &session, &pressing_the_button()).await;
    let assertion = authenticator.assert(&started.unwrap().unwrap(), user.webauthn_id);
    let outcome = finish_passkey_sign_in(&env, &session, &assertion)
        .await
        .unwrap();
    assert_eq!(outcome.unwrap_err(), PasskeySignInProblem::UnknownPasskey);
}
