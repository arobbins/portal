use axum::body::to_bytes;
use axum::http::StatusCode;
use sqlx::PgPool;

use crate::account::tabs::AccountPage;
use crate::billing::pages::payment_confirmation::CONFIRM_MODAL;
use crate::billing::testing::FakeStripe;
use crate::state_machines::testing::{Browser, assets};
use crate::user::testing::{TEST_PASSWORD, active_user};

async fn signed_in(db: &PgPool, email: &str) -> Browser {
    let stripe = FakeStripe::start().await;
    let app = stripe.app(db);
    active_user(email, &app.db).await;
    let mut browser = Browser::new(&app, &assets(), [10, 22, 0, 1]);
    assert!(browser.sign_in(email, TEST_PASSWORD).await);
    browser
}

async fn plan_html(browser: &mut Browser) -> String {
    let response = browser.get(&AccountPage::Plan.path()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    String::from_utf8(bytes.to_vec()).unwrap()
}

fn has_modal(html: &str) -> bool {
    html.contains(&format!("id=\"{CONFIRM_MODAL}\""))
}

#[sqlx::test]
async fn the_confirmation_modal_comes_only_with_the_first_load_after_paying(db: PgPool) {
    let mut browser = signed_in(&db, "paid-once@example.test").await;
    browser.get("/account/checkout/paid").await;

    let first = plan_html(&mut browser).await;
    assert!(has_modal(&first));
    assert!(first.contains("Payment received. Your plan will update in a moment."));

    let reload = plan_html(&mut browser).await;
    assert!(!has_modal(&reload));
    assert!(reload.contains("Payment received. Your plan will update in a moment."));
}

#[sqlx::test]
async fn no_confirmation_modal_after_cancelling_or_on_a_plain_visit(db: PgPool) {
    let mut browser = signed_in(&db, "paid-never@example.test").await;
    assert!(!has_modal(&plan_html(&mut browser).await));

    browser.get("/account/checkout/cancelled").await;
    let cancelled = plan_html(&mut browser).await;
    assert!(!has_modal(&cancelled));
    assert!(cancelled.contains("Checkout cancelled. You haven't been charged."));
}
