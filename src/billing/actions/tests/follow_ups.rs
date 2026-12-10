use sqlx::PgPool;

use super::*;
use crate::admin::actions::{TargetUser, delete_user};
use crate::billing::jobs::{CancelStripeSubscription, UpdateStripeCustomerEmail};
use crate::billing::testing::FakeStripe;
use crate::jobs::{Handler, Job, Worker};
use crate::state_machines::testing::admin_caller;

#[sqlx::test]
async fn an_email_change_updates_the_stripe_customer(db: PgPool) {
    let stripe = FakeStripe::start().await;
    let app = stripe.app(&db);
    let user = customer("before@example.test", CUSTOMER, &db).await;
    let mut tx = db.begin().await.unwrap();
    crate::user::queries::query_update_user_email(user.id, "after@example.test", &mut *tx)
        .await
        .unwrap()
        .unwrap();
    crate::billing::follow_email_change(user.id, &mut tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let worker = Worker::new(
        app.clone(),
        vec![Handler::of::<UpdateStripeCustomerEmail>()],
    );

    assert!(worker.run_next().await.unwrap());

    let updates = stripe.seen_at("POST", &format!("/v1/customers/{CUSTOMER}"));
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].field("email"), Some("after@example.test"));
    let free = active_user("never-paid@example.test", &db).await;
    let mut tx = db.begin().await.unwrap();
    crate::billing::follow_email_change(free.id, &mut tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert!(queued("update_stripe_customer_email", &db).await.is_empty());
}

async fn queue_email_update(email: &str, db: &PgPool) {
    let payload = serde_json::json!({ "customer": CUSTOMER, "email": email });
    sqlx::query!(
        "INSERT INTO jobs (kind, payload) VALUES ($1, $2)",
        UpdateStripeCustomerEmail::KIND,
        payload,
    )
    .execute(db)
    .await
    .unwrap();
}

#[sqlx::test]
async fn a_late_email_update_sends_the_email_the_account_has_now(db: PgPool) {
    let stripe = FakeStripe::start().await;
    let app = stripe.app(&db);
    let user = customer("newest@example.test", CUSTOMER, &db).await;
    queue_email_update("older@example.test", &db).await;
    let worker = Worker::new(
        app.clone(),
        vec![Handler::of::<UpdateStripeCustomerEmail>()],
    );

    assert!(worker.run_next().await.unwrap());

    let updates = stripe.seen_at("POST", &format!("/v1/customers/{CUSTOMER}"));
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].field("email"), Some(user.email.as_str()));
}

#[sqlx::test]
async fn an_email_update_for_a_deleted_customer_is_dropped(db: PgPool) {
    let stripe = FakeStripe::start().await;
    let app = stripe.app(&db);
    let user = customer("gone-soon@example.test", CUSTOMER, &db).await;
    queue_email_update("gone-soon@example.test", &db).await;
    crate::user::queries::query_delete_user(user.id, &db)
        .await
        .unwrap();
    let worker = Worker::new(
        app.clone(),
        vec![Handler::of::<UpdateStripeCustomerEmail>()],
    );

    assert!(worker.run_next().await.unwrap());

    assert!(
        stripe
            .seen_at("POST", &format!("/v1/customers/{CUSTOMER}"))
            .is_empty()
    );
    assert!(
        queued(UpdateStripeCustomerEmail::KIND, &db)
            .await
            .is_empty()
    );
}

#[sqlx::test]
async fn an_admin_deletion_cancels_the_subscription_too(db: PgPool) {
    let stripe = FakeStripe::start().await;
    let app = stripe.app(&db);
    let user = customer("removed@example.test", CUSTOMER, &db).await;
    let event = subscription(
        "customer.subscription.created",
        "evt_1",
        1_800_000_000,
        "active",
        false,
    );
    deliver(&app, &event).await;
    let admin = admin_caller("deleting-admin@example.test", &db).await;
    let target = TargetUser {
        id: user.public_id.clone(),
    };

    delete_user(&app.env(None), &admin, &target)
        .await
        .unwrap()
        .unwrap();

    let jobs = queued(CancelStripeSubscription::KIND, &db).await;
    assert_eq!(
        jobs,
        [serde_json::json!({ "subscription": "sub_1", "refund": false })]
    );
}
