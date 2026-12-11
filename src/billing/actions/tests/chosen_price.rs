use sqlx::PgPool;

use super::*;
use crate::auth::actions::{Register, finish_registrations, register};
use crate::auth::token_purpose::TokenPurpose;
use crate::routes::LOGIN_PATH;
use crate::state_machines::testing::{Browser, assets};

fn signing_up(email: &str, price: Option<&str>) -> Register {
    Register {
        authorize: None,
        price: price.map(str::to_string),
        name: "Chooser".to_string(),
        email: email.to_string(),
        time_zone: None,
    }
}

async fn link_payload_of(email: &str, db: &PgPool) -> Option<String> {
    sqlx::query_scalar!(
        "SELECT payload FROM user_tokens WHERE user_id = (SELECT id FROM users WHERE email = $1)",
        email,
    )
    .fetch_one(db)
    .await
    .unwrap()
}

#[sqlx::test]
async fn only_a_real_price_id_travels_with_the_registration_link(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);

    register(&env, &signing_up("chose@example.test", Some("price_pro")))
        .await
        .unwrap()
        .unwrap();
    register(&env, &signing_up("junk@example.test", Some("../customers")))
        .await
        .unwrap()
        .unwrap();
    finish_registrations(&app).await;

    assert_eq!(
        link_payload_of("chose@example.test", &db).await.as_deref(),
        Some("price_pro")
    );
    assert_eq!(link_payload_of("junk@example.test", &db).await, None);
    let forced =
        sqlx::query!("UPDATE user_tokens SET payload = 'not a price' WHERE payload = 'price_pro'")
            .execute(&db)
            .await;
    assert!(forced.is_err(), "the payload CHECK accepts only price ids");
}

#[sqlx::test]
async fn opening_sign_in_with_a_price_remembers_only_a_real_one(db: PgPool) {
    let app = App::for_tests(db.clone());
    let assets = assets();
    let mut chooser = Browser::new(&app, &assets, [198, 51, 130, 1]);
    let mut prober = Browser::new(&app, &assets, [198, 51, 130, 2]);

    chooser.get(&format!("{LOGIN_PATH}?price=price_pro")).await;
    prober
        .get(&format!("{LOGIN_PATH}?price=price_%2F..%2Fx"))
        .await;

    let chosen = chooser.session_value("after_sign_in").await.unwrap();
    assert_eq!(chosen["handoff"]["Checkout"], "price_pro");
    assert!(prober.session_value("after_sign_in").await.is_none());
}

#[sqlx::test]
async fn opening_the_registration_link_reads_no_price_and_consumes_nothing(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let chooser = signing_up("opened@example.test", Some("price_pro"));
    register(&env, &chooser).await.unwrap().unwrap();
    finish_registrations(&app).await;
    let emails: String = queued("send_email", &db)
        .await
        .into_iter()
        .map(|job| job.to_string())
        .collect();
    let link_start = TokenPurpose::EmailVerification.path("");
    let start = emails.find(&link_start).unwrap();
    let path: String = emails[start..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '/' || *c == '-')
        .collect();
    let mut browser = Browser::new(&app, &assets(), [198, 51, 130, 3]);

    let page = browser.get(&path).await;

    assert_eq!(page.status(), axum::http::StatusCode::OK);
    assert!(browser.session_value("chosen_price").await.is_none());
    let payload = link_payload_of("opened@example.test", &db).await;
    assert_eq!(payload.as_deref(), Some("price_pro"));
}
