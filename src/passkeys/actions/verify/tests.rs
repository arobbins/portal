use sqlx::PgPool;

use super::*;
use crate::action::{ActionError, Denied};
use crate::api::scope::ApiScope;
use crate::auth::reauth::take_passkey_proof;
use crate::env::App;
use crate::ids::ApiTokenId;
use crate::passkeys::actions::registration::{
    StartRegistration, finish_passkey_registration, start_passkey_registration,
};
use crate::passkeys::testing::{Authenticator, a_credential, session};
use crate::rate_limit::{Browser, lock_out_account_everywhere};
use crate::user::model::User;
use crate::user::testing::{TEST_PASSWORD, active_user};

async fn add_passkey(env: &Env<'_>, user: &std::sync::Arc<User>) -> Authenticator {
    let caller = Caller::browser(user.clone());
    let session = session();
    let authenticator = Authenticator::new();
    let with_password = StartRegistration {
        current_password: Some(TEST_PASSWORD.to_string()),
    };
    let adding = start_passkey_registration(env, &session, &caller, &with_password).await;
    let created = authenticator.create(&adding.unwrap().unwrap());
    finish_passkey_registration(env, &session, &caller, &created)
        .await
        .unwrap()
        .unwrap();
    authenticator
}

#[sqlx::test]
async fn an_api_token_can_never_confirm_with_a_passkey(db: PgPool) {
    let user = active_user("verifier@example.test", &db).await;
    let app = App::for_tests(db);
    let env = app.env(None);
    let caller = Caller::api_token(user, ApiTokenId::new(1), ApiScope::ALL.to_vec());
    let session = session();

    let started = start_passkey_verification(&env, &session, &caller)
        .await
        .unwrap();
    let finished = finish_passkey_verification(&env, &session, &caller, &a_credential())
        .await
        .unwrap();

    assert_eq!(started, Err(ActionError::Denied(Denied::BrowserOnly)));
    assert_eq!(finished, Err(ActionError::Denied(Denied::BrowserOnly)));
}

#[sqlx::test]
async fn an_account_without_passkeys_is_told_to_use_its_password(db: PgPool) {
    let user = active_user("verifier@example.test", &db).await;
    let app = App::for_tests(db);
    let env = app.env(None);
    let caller = Caller::browser(user.clone());

    assert!(!has_passkey(&env, user.id).await.unwrap());
    assert_eq!(
        start_passkey_verification(&env, &session(), &caller)
            .await
            .unwrap(),
        Err(ActionError::Problem(VerifyPasskeyProblem::NoPasskeys))
    );
}

#[sqlx::test]
async fn finishing_without_a_started_request_grants_nothing(db: PgPool) {
    let user = active_user("verifier@example.test", &db).await;
    let app = App::for_tests(db);
    let env = app.env(None);
    let caller = Caller::browser(user.clone());
    let session = session();

    let outcome = finish_passkey_verification(&env, &session, &caller, &a_credential())
        .await
        .unwrap();

    assert_eq!(
        outcome,
        Err(ActionError::Problem(VerifyPasskeyProblem::Ceremony(
            CeremonyProblem::Expired
        )))
    );
    assert_eq!(
        take_passkey_proof(&session, &user, env.now())
            .await
            .unwrap(),
        None
    );
}

#[sqlx::test]
async fn an_account_locked_out_by_wrong_passwords_can_still_confirm_with_its_passkey(db: PgPool) {
    let user = active_user("verifier@example.test", &db).await;
    let app = App::for_tests(db);
    let env = app.env("203.0.113.7".parse().ok());
    let caller = Caller::browser(user.clone());
    let session = session();
    let authenticator = add_passkey(&env, &user).await;
    let limits = env.limits();
    lock_out_account_everywhere(limits, &user.email).await;
    while !limits.login_blocked(&user.email, env.ip).await.unwrap() {
        limits
            .take_login_attempt(&user.email, env.ip, Browser::Known)
            .await
            .unwrap();
    }

    let started = start_passkey_verification(&env, &session, &caller)
        .await
        .unwrap()
        .unwrap();
    let assertion = authenticator.assert(&started, user.webauthn_id);
    let outcome = finish_passkey_verification(&env, &session, &caller, &assertion)
        .await
        .unwrap();

    assert_eq!(outcome, Ok(()));
    let proof = take_passkey_proof(&session, &user, env.now())
        .await
        .unwrap();
    assert!(proof.is_some());
}

#[sqlx::test]
async fn the_owners_passkey_confirms_who_they_are(db: PgPool) {
    let user = active_user("verifier@example.test", &db).await;
    let app = App::for_tests(db);
    let env = app.env(None);
    let caller = Caller::browser(user.clone());
    let session = session();
    let authenticator = add_passkey(&env, &user).await;

    let started = start_passkey_verification(&env, &session, &caller)
        .await
        .unwrap()
        .unwrap();
    let assertion = authenticator.assert(&started, user.webauthn_id);
    let outcome = finish_passkey_verification(&env, &session, &caller, &assertion)
        .await
        .unwrap();

    assert_eq!(started["origin"], app.config.origin());
    assert!(has_passkey(&env, user.id).await.unwrap());
    assert_eq!(outcome, Ok(()));
    let proof = take_passkey_proof(&session, &user, env.now())
        .await
        .unwrap();
    assert!(proof.is_some());
}

#[sqlx::test]
async fn a_passkey_that_is_not_the_owners_confirms_nothing_and_uses_up_the_request(db: PgPool) {
    let user = active_user("verifier@example.test", &db).await;
    let app = App::for_tests(db);
    let env = app.env(None);
    let caller = Caller::browser(user.clone());
    let session = session();
    add_passkey(&env, &user).await;
    let not_verified = Err(ActionError::Problem(VerifyPasskeyProblem::Ceremony(
        CeremonyProblem::NotVerified,
    )));

    let started = start_passkey_verification(&env, &session, &caller)
        .await
        .unwrap()
        .unwrap();
    let forged = Authenticator::new().assert(&started, user.webauthn_id);
    let outcome = finish_passkey_verification(&env, &session, &caller, &forged)
        .await
        .unwrap();
    let again = finish_passkey_verification(&env, &session, &caller, &forged)
        .await
        .unwrap();

    assert_eq!(outcome, not_verified);
    assert_eq!(
        again,
        Err(ActionError::Problem(VerifyPasskeyProblem::Ceremony(
            CeremonyProblem::Expired
        )))
    );
    assert_eq!(
        take_passkey_proof(&session, &user, env.now())
            .await
            .unwrap(),
        None
    );
}

#[sqlx::test]
async fn starting_is_limited_per_ip(db: PgPool) {
    let user = active_user("verifier@example.test", &db).await;
    let app = App::for_tests(db);
    let env = app.env("203.0.113.30".parse().ok());
    let caller = Caller::browser(user.clone());
    let session = session();
    while env.limits().allow_passkey_challenge(env.ip).await.unwrap() {}

    let refused = start_passkey_verification(&env, &session, &caller)
        .await
        .unwrap();

    assert_eq!(
        refused,
        Err(ActionError::Problem(VerifyPasskeyProblem::TooManyAttempts))
    );
}
