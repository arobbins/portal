use serde_json::{Value, json};
use sqlx::PgPool;

use super::*;
use crate::action::Denied;
use crate::api::registry::tools;
use crate::api::scope::ApiScope;
use crate::api::tool::ToolOutcome;
use crate::billing::testing::{FakeStripe, SubscriptionStatus, set_subscription_status, subscribe};
use crate::entitlement::Feature;
use crate::env::{App, Env};
use crate::oauth::grant::issue_tokens;
use crate::oauth::testing::{connect_test_app, refresh_request};
use crate::permission::Permission;
use crate::user::testing::active_user;

async fn caller_for(app: &App, access_token: &str) -> Caller {
    app_caller(access_token, app.clock.now(), &app.db)
        .await
        .unwrap()
        .expect("the connection is still listed and its token still signs in")
}

async fn call(env: &Env<'_>, caller: &Caller, name: &str) -> ToolOutcome {
    let all = tools();
    let tool = all.iter().find(|tool| tool.name() == name).unwrap();
    (tool.run)(env, caller, json!({})).await.unwrap()
}

fn failed_code(outcome: &ToolOutcome) -> Option<Value> {
    match outcome {
        ToolOutcome::Failed(problem) => Some(problem["code"].clone()),
        ToolOutcome::Success(_) | ToolOutcome::InvalidArguments(_) => None,
    }
}

async fn connections(db: &PgPool) -> i64 {
    sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM oauth_connections"#)
        .fetch_one(db)
        .await
        .unwrap()
}

#[sqlx::test]
async fn an_ended_plan_pauses_the_connection_until_the_account_has_pro_again(db: PgPool) {
    let stripe = FakeStripe::start().await;
    let app = stripe.app(&db);
    let env = app.env(None);
    let user = active_user("paused@example.test", &db).await;
    let first = subscribe(user.id, "pro", SubscriptionStatus::Active, &db).await;
    let (client, tokens) = connect_test_app(&app, &user, &[ApiScope::ProfileRead]).await;
    let working = caller_for(&app, &tokens.access_token).await;
    let connection = working.app().unwrap().connection_id;
    assert!(matches!(
        call(&env, &working, "get_profile").await,
        ToolOutcome::Success(_)
    ));

    set_subscription_status(&first, SubscriptionStatus::Ended, &db).await;

    let paused = caller_for(&app, &tokens.access_token).await;
    assert_eq!(
        paused.require(Permission::ViewProfile),
        Err(Denied::UpgradeRequired(Feature::ConnectedApps))
    );
    let refused = call(&env, &paused, "get_profile").await;
    assert_eq!(failed_code(&refused), Some(json!("upgrade_required")));
    let ToolOutcome::Failed(problem) = &refused else {
        unreachable!()
    };
    assert_eq!(
        problem["detail"],
        format!(
            "Connected apps need the Pro plan. Upgrade at {}.",
            app.url("/pricing")
        )
    );
    assert!(matches!(
        call(&env, &paused, "list_plans").await,
        ToolOutcome::Success(_)
    ));

    let refreshed = issue_tokens(&env, &refresh_request(&env, &client, &tokens.refresh_token))
        .await
        .unwrap()
        .expect("a paused connection can still refresh its tokens");
    assert_eq!(connections(&db).await, 1);

    subscribe(user.id, "pro", SubscriptionStatus::Active, &db).await;

    let resumed = caller_for(&app, &refreshed.access_token).await;
    assert_eq!(resumed.app().unwrap().connection_id, connection);
    assert!(matches!(
        call(&env, &resumed, "get_profile").await,
        ToolOutcome::Success(_)
    ));
}

#[sqlx::test]
async fn a_connection_keeps_working_while_cancelling_or_past_due(db: PgPool) {
    let app = App::for_tests(db.clone());
    let user = active_user("keeps@example.test", &db).await;
    let subscription = subscribe(user.id, "pro", SubscriptionStatus::Active, &db).await;
    let (_, tokens) = connect_test_app(&app, &user, &[ApiScope::ProfileRead]).await;

    for status in [SubscriptionStatus::Cancelling, SubscriptionStatus::PastDue] {
        set_subscription_status(&subscription, status, &db).await;
        let caller = caller_for(&app, &tokens.access_token).await;
        assert_eq!(
            caller.require(Permission::ViewProfile),
            Ok(()),
            "{status:?}"
        );
    }
}

#[sqlx::test]
async fn an_admins_connection_works_on_free_until_they_stop_being_an_admin(db: PgPool) {
    let app = App::for_tests(db.clone());
    let user = active_user("admin-app@example.test", &db).await;
    let subscription = subscribe(user.id, "pro", SubscriptionStatus::Active, &db).await;
    let (_, tokens) = connect_test_app(&app, &user, &[ApiScope::ProfileRead]).await;
    set_subscription_status(&subscription, SubscriptionStatus::Ended, &db).await;

    crate::user::testing::make_admin(&user.email, &db).await;
    let admin = caller_for(&app, &tokens.access_token).await;
    assert_eq!(admin.require(Permission::ViewProfile), Ok(()));

    crate::user::queries::query_set_role_by_email(
        &user.email,
        crate::user::model::Role::Subscriber,
        time::OffsetDateTime::now_utc(),
        &db,
    )
    .await
    .unwrap()
    .unwrap();
    let demoted = caller_for(&app, &tokens.access_token).await;
    assert_eq!(
        demoted.require(Permission::ViewProfile),
        Err(Denied::UpgradeRequired(Feature::ConnectedApps))
    );
}
