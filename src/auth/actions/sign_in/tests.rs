use std::net::{IpAddr, Ipv4Addr};

use sqlx::PgPool;

use super::*;
use crate::env::App;
use crate::user::testing::{TEST_PASSWORD, active_user};

fn signing_in(email: &str, password: &str) -> SignIn {
    SignIn {
        email: email.to_string(),
        password: password.to_string(),
    }
}

fn from(last: u8) -> Option<IpAddr> {
    Some(IpAddr::V4(Ipv4Addr::new(203, 0, 113, last)))
}

#[sqlx::test]
async fn concurrent_wrong_passwords_are_checked_at_most_five_times(db: PgPool) {
    let app = App::for_tests(db.clone());
    let user = active_user("guessed@example.test", &db).await;
    let mut guesses = tokio::task::JoinSet::new();
    for _ in 0..10 {
        let app = app.clone();
        let input = signing_in(&user.email, "not-the-password");
        guesses.spawn(async move {
            sign_in_with_password(&app.env(from(1)), &input, None)
                .await
                .unwrap()
                .unwrap_err()
        });
    }

    let answers = guesses.join_all().await;

    let wrong = answers
        .iter()
        .filter(|&&answer| answer == SignInProblem::InvalidCredentials)
        .count();
    assert_eq!(wrong, 5, "{answers:?}");
    let right = signing_in(&user.email, TEST_PASSWORD);
    assert_eq!(
        sign_in_with_password(&app.env(from(1)), &right, None)
            .await
            .unwrap()
            .unwrap_err(),
        SignInProblem::TooManyAttempts
    );
    assert!(
        sign_in_with_password(&app.env(from(2)), &right, None)
            .await
            .unwrap()
            .is_ok()
    );
}

#[sqlx::test]
async fn a_browser_that_signed_in_before_gets_past_an_account_wide_lockout(db: PgPool) {
    let app = App::for_tests(db.clone());
    let user = active_user("locked-out@example.test", &db).await;
    let method = crate::devices::lifecycle::SignInMethod::Password;
    let known = crate::devices::known::recognize_device(&app.env(None), &user, None, method, "")
        .await
        .unwrap();
    let wrong = signing_in(&user.email, "not-the-password");
    for attacker in 1..=50 {
        sign_in_with_password(&app.env(from(attacker)), &wrong, None)
            .await
            .unwrap()
            .unwrap_err();
    }
    let right = signing_in(&user.email, TEST_PASSWORD);

    let forged = "x".repeat(32);
    let neighbour = active_user("neighbour@example.test", &db).await;
    let someone_elses =
        crate::devices::known::recognize_device(&app.env(None), &neighbour, None, method, "")
            .await
            .unwrap();

    let stranger = sign_in_with_password(&app.env(from(200)), &right, None).await;
    let forger = sign_in_with_password(&app.env(from(201)), &right, Some(&forged)).await;
    let borrowed = sign_in_with_password(&app.env(from(203)), &right, Some(&someone_elses)).await;
    let owner = sign_in_with_password(&app.env(from(202)), &right, Some(&known)).await;

    assert_eq!(
        stranger.unwrap().unwrap_err(),
        SignInProblem::TooManyAttempts
    );
    assert_eq!(forger.unwrap().unwrap_err(), SignInProblem::TooManyAttempts);
    assert_eq!(
        borrowed.unwrap().unwrap_err(),
        SignInProblem::TooManyAttempts
    );
    assert!(owner.unwrap().is_ok());
}
