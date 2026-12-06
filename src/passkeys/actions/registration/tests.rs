use sqlx::PgPool;

use super::*;
use crate::action::ActionError;
use crate::env::App;
use crate::passkeys::testing::session;
use crate::user::testing::{TEST_PASSWORD, active_user};
use webauthn_rs::prelude::PasskeyRegistration;

fn an_unverifiable_response() -> RegisterPublicKeyCredential {
    serde_json::from_value(json!({
        "id": "AAAA",
        "rawId": "AAAA",
        "type": "public-key",
        "response": { "attestationObject": "AAAA", "clientDataJSON": "AAAA" },
        "extensions": {}
    }))
    .unwrap()
}

#[sqlx::test]
async fn adding_a_passkey_without_the_password_needs_a_fresh_prompt(db: PgPool) {
    let user = active_user("adder@example.test", &db).await;
    let app = App::for_tests(db);
    let env = app.env(None);
    let caller = Caller::browser(user);
    let session = session();
    let input = StartRegistration {
        current_password: None,
    };

    let started = start_passkey_registration(&env, &session, &caller, &input)
        .await
        .unwrap();

    assert_eq!(
        started,
        Err(ActionError::Problem(StartRegistrationProblem::SetupExpired))
    );
    assert!(
        take_ceremony::<PasskeyRegistration>(&session, REGISTRATION_STATE, env.now())
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test]
async fn a_response_that_does_not_verify_adds_no_passkey(db: PgPool) {
    let user = active_user("adder@example.test", &db).await;
    let app = App::for_tests(db);
    let env = app.env(None);
    let caller = Caller::browser(user.clone());
    let session = session();
    let input = StartRegistration {
        current_password: Some(TEST_PASSWORD.to_string()),
    };
    let started = start_passkey_registration(&env, &session, &caller, &input).await;
    assert!(started.unwrap().is_ok());

    let response = an_unverifiable_response();
    let finished = finish_passkey_registration(&env, &session, &caller, &response)
        .await
        .unwrap();

    assert_eq!(
        finished,
        Err(ActionError::Problem(CeremonyProblem::NotVerified))
    );
    let saved = query_list_passkeys(user.id, env.db()).await.unwrap();
    assert!(saved.is_empty());
}
