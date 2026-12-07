use std::sync::Arc;

use serde_json::json;
use sqlx::PgPool;

use super::*;
use crate::action::Caller;
use crate::api::scope::ApiScope;
use crate::billing::actions::get_billing;
use crate::billing::testing::{SubscriptionStatus, set_subscription_status, subscribe};
use crate::env::App;
use crate::ids::ApiTokenId;
use crate::user::queries::{query_get_user_by_id, query_set_role_by_email};
use crate::user::testing::{active_user, make_admin};

async fn features_now(user: &User, db: &PgPool) -> Features {
    let fresh = query_get_user_by_id(user.id, db).await.unwrap().unwrap();
    account_features(&fresh, db).await.unwrap()
}

#[test]
fn free_includes_nothing_paid_and_pro_includes_connected_apps() {
    assert_eq!(plan_features(FREE_PLAN_KEY), &[] as &[Feature]);
    assert_eq!(plan_features("pro"), &[Feature::ConnectedApps]);
}

#[test]
fn a_paid_plan_the_app_does_not_know_gets_frees_features() {
    for unknown in ["business", "Pro", "", "pro "] {
        assert_eq!(
            plan_features(unknown),
            plan_features(FREE_PLAN_KEY),
            "{unknown:?}"
        );
    }
}

#[sqlx::test]
async fn an_unknown_paid_plans_subscriber_gets_frees_features(db: PgPool) {
    let user = active_user("business@example.test", &db).await;
    subscribe(user.id, "business", SubscriptionStatus::Active, &db).await;

    assert_eq!(features_now(&user, &db).await, Features::NONE);
}

#[sqlx::test]
async fn active_cancelling_and_past_due_keep_the_plan_and_ended_falls_back_to_free(db: PgPool) {
    let user = active_user("statuses@example.test", &db).await;
    assert_eq!(features_now(&user, &db).await, Features::NONE);
    let pro = Features::of(&[Feature::ConnectedApps]);
    let subscription = subscribe(user.id, "pro", SubscriptionStatus::Active, &db).await;
    assert_eq!(features_now(&user, &db).await, pro);

    for status in [
        SubscriptionStatus::PastDue,
        SubscriptionStatus::Active,
        SubscriptionStatus::Cancelling,
    ] {
        set_subscription_status(&subscription, status, &db).await;
        assert_eq!(features_now(&user, &db).await, pro, "{status:?}");
    }

    set_subscription_status(&subscription, SubscriptionStatus::Ended, &db).await;
    assert_eq!(features_now(&user, &db).await, Features::NONE);

    subscribe(user.id, "pro", SubscriptionStatus::Active, &db).await;
    assert_eq!(features_now(&user, &db).await, pro);
}

#[sqlx::test]
async fn admins_have_every_feature_whatever_their_plan(db: PgPool) {
    let user = active_user("boss@example.test", &db).await;
    subscribe(user.id, "business", SubscriptionStatus::Active, &db).await;

    make_admin(&user.email, &db).await;
    assert_eq!(features_now(&user, &db).await, Features::all());

    query_set_role_by_email(
        &user.email,
        Role::Subscriber,
        time::OffsetDateTime::now_utc(),
        &db,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(features_now(&user, &db).await, Features::NONE);
}

#[test]
fn features_follow_the_role_and_the_current_subscription() {
    assert_eq!(features_of(Role::Admin, None), Features::all());
    assert_eq!(features_of(Role::Subscriber, None), Features::NONE);
}

#[sqlx::test]
async fn the_billing_read_lists_the_accounts_features_for_any_token(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let free = active_user("free-api@example.test", &db).await;
    let pro = active_user("pro-api@example.test", &db).await;
    subscribe(pro.id, "pro", SubscriptionStatus::Active, &db).await;
    let admin = active_user("admin-api@example.test", &db).await;
    make_admin(&admin.email, &db).await;
    let admin = Arc::new(query_get_user_by_id(admin.id, &db).await.unwrap().unwrap());

    for (user, expected) in [
        (free, json!([])),
        (pro, json!(["connected_apps"])),
        (admin, json!(["connected_apps"])),
    ] {
        let scopes = vec![ApiScope::BillingRead];
        let token = Caller::api_token(user.clone(), ApiTokenId::new(1), scopes);
        let billing = get_billing(&env, &token).await.unwrap().unwrap();
        let body = serde_json::to_value(&billing).unwrap();
        assert_eq!(body["features"], expected, "{}", user.email);
    }
}
