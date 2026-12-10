use sqlx::PgPool;

use super::*;
use crate::billing::jobs::CancelStripeSubscription;
use crate::billing::testing::FakeStripe;
use crate::jobs::Job;

fn refund_of(sub: &str) -> CancelStripeSubscription {
    CancelStripeSubscription {
        subscription: sub.to_string(),
        refund: true,
    }
}

#[sqlx::test]
async fn a_refund_stripe_already_made_counts_as_done(db: PgPool) {
    let stripe = FakeStripe::start().await;
    let app = stripe.app(&db);
    stripe.reject_refunds_with("charge_already_refunded");

    let outcome = refund_of("sub_2").run(&app).await;

    assert!(outcome.is_ok(), "{outcome:?}");
    assert_eq!(stripe.seen_at("POST", "/v1/refunds").len(), 1);
}

#[sqlx::test]
async fn another_refund_rejection_is_retried(db: PgPool) {
    let stripe = FakeStripe::start().await;
    let app = stripe.app(&db);
    stripe.reject_refunds_with("charge_disputed");

    assert!(refund_of("sub_2").run(&app).await.is_err());
}

#[sqlx::test]
async fn nothing_paid_yet_cancels_without_a_refund(db: PgPool) {
    let stripe = FakeStripe::start().await;
    let app = stripe.app(&db);
    for invoices in [
        json!([]),
        json!([{ "id": "in_free", "amount_paid": 0, "payment_intent": null }]),
    ] {
        stripe.set_invoices(invoices);

        let outcome = refund_of("sub_2").run(&app).await;

        assert!(outcome.is_ok(), "{outcome:?}");
    }
    assert_eq!(stripe.seen_at("DELETE", "/v1/subscriptions/sub_2").len(), 2);
    assert!(stripe.seen_at("POST", "/v1/refunds").is_empty());
}

#[sqlx::test]
async fn every_stripe_request_pins_the_api_version(db: PgPool) {
    let stripe = FakeStripe::start().await;
    let app = stripe.app(&db);

    refund_of("sub_2").run(&app).await.unwrap();

    let seen = stripe.seen();
    assert!(!seen.is_empty());
    for request in seen {
        assert_eq!(
            request.stripe_version.as_deref(),
            Some(crate::stripe::API_VERSION),
            "{}",
            request.path
        );
    }
}

#[sqlx::test]
async fn the_refund_reads_the_invoice_payment_and_falls_back_to_the_old_fields(db: PgPool) {
    let stripe = FakeStripe::start().await;
    let app = stripe.app(&db);

    refund_of("sub_2").run(&app).await.unwrap();
    stripe.set_invoices(json!([{ "id": "in_old", "amount_paid": 1200, "charge": "ch_old" }]));
    refund_of("sub_3").run(&app).await.unwrap();

    let refunds = stripe.seen_at("POST", "/v1/refunds");
    assert_eq!(refunds[0].field("payment_intent"), Some("pi_fake"));
    assert_eq!(refunds[1].field("charge"), Some("ch_old"));
    let lists = stripe.seen_at("GET", "/v1/invoices");
    assert!(
        lists[0]
            .query
            .as_deref()
            .is_some_and(|query| query.contains("data.payments")),
        "{:?}",
        lists[0].query
    );
}

#[sqlx::test]
async fn a_retry_after_the_cancel_went_through_still_refunds(db: PgPool) {
    let stripe = FakeStripe::start().await;
    let app = stripe.app(&db);
    stripe.reject_refunds_with("charge_disputed");
    assert!(refund_of("sub_2").run(&app).await.is_err());
    stripe.accept_refunds();

    let retried = refund_of("sub_2").run(&app).await;

    assert!(retried.is_ok(), "{retried:?}");
    assert_eq!(stripe.seen_at("DELETE", "/v1/subscriptions/sub_2").len(), 2);
    assert_eq!(stripe.seen_at("POST", "/v1/refunds").len(), 2);
}
