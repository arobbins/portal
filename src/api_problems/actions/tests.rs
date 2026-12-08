use std::sync::Arc;

use sqlx::PgPool;
use time::{Duration, OffsetDateTime};

use super::*;
use crate::action::{ActionError, ConnectedApp, Denied};
use crate::api::problem_count::ProblemSignal;
use crate::api::scope::ApiScope;
use crate::api_problems::count::count_api_problem;
use crate::api_tokens::testing::issue_token;
use crate::env::{App, Clock};
use crate::ids::ConnectionId;
use crate::state_machines::testing::admin_caller;
use crate::user::model::User;
use crate::user::testing::active_user;

const START: i64 = 1_800_000_000;

fn at(minutes: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(START).unwrap() + Duration::minutes(minutes)
}

fn too_long() -> ProblemSignal {
    ProblemSignal::new("update-profile", "name_too_long", Some("name"))
}

async fn token_caller(user: &Arc<User>, db: &PgPool) -> (Caller, String) {
    let token = issue_token(user.id, &["profile:write"], Duration::days(1), db).await;
    let caller = Caller::api_token(user.clone(), token.id, vec![ApiScope::ProfileWrite]);
    (caller, token.public_id)
}

fn app_caller(user: &Arc<User>, label: &str) -> Caller {
    let app = ConnectedApp {
        connection_id: ConnectionId::new(1),
        public_id: "app_test".to_string(),
        scopes: vec![ApiScope::ProfileWrite],
        label: label.to_string(),
    };
    Caller::connected_app(user.clone(), app)
}

async fn count_at(db: &PgPool, minutes: i64, caller: &Caller, signal: &ProblemSignal) {
    let mut app = App::for_tests(db.clone());
    app.clock = Clock::Fixed(at(minutes));
    let env = app.env(None);
    count_api_problem(&env, caller, signal).await.unwrap();
}

async fn listed(db: &PgPool, caller: &Caller) -> Vec<ApiProblemView> {
    let app = App::for_tests(db.clone());
    list_api_problems(&app.env(None), caller)
        .await
        .unwrap()
        .unwrap()
}

#[sqlx::test]
async fn each_account_and_client_keeps_its_own_count_and_times(db: PgPool) {
    let admin = admin_caller("problems-admin@example.test", &db).await;
    let ada = active_user("ada@example.test", &db).await;
    let (token, token_id) = token_caller(&ada, &db).await;
    let claude = app_caller(&ada, "Claude (claude.ai)");

    count_at(&db, 0, &token, &too_long()).await;
    count_at(&db, 5, &token, &too_long()).await;
    count_at(&db, 3, &claude, &too_long()).await;

    let signals = listed(&db, &admin).await;
    assert_eq!(signals.len(), 1);
    let signal = &signals[0];
    assert_eq!(signal.key.subject(), "update-profile name_too_long name");
    assert_eq!((signal.errors(), signal.accounts()), (3, 1));
    assert_eq!((signal.first_seen_at, signal.last_seen_at), (at(0), at(5)));
    let lines: Vec<(&str, &str, i64)> = signal
        .lines
        .iter()
        .map(|line| {
            let email = line.account.as_ref().unwrap().email.as_str();
            (email, line.client.as_str(), line.count)
        })
        .collect();
    assert_eq!(
        lines,
        [
            ("ada@example.test", token_id.as_str(), 2),
            ("ada@example.test", "Claude (claude.ai)", 1)
        ]
    );
}

#[sqlx::test]
async fn the_most_recently_seen_signal_comes_first(db: PgPool) {
    let admin = admin_caller("order-admin@example.test", &db).await;
    let ada = active_user("ada@example.test", &db).await;
    let (token, _) = token_caller(&ada, &db).await;
    let bad_json = ProblemSignal::new("update-profile", "invalid_json", None);
    let unknown = ProblemSignal::unknown_tool();

    count_at(&db, 0, &token, &too_long()).await;
    count_at(&db, 1, &token, &bad_json).await;
    count_at(&db, 2, &token, &unknown).await;
    count_at(&db, 3, &token, &too_long()).await;

    let order: Vec<String> = listed(&db, &admin)
        .await
        .iter()
        .map(|signal| signal.key.subject())
        .collect();
    assert_eq!(
        order,
        [
            "update-profile name_too_long name",
            "unknown unknown_tool",
            "update-profile invalid_json"
        ]
    );
}

#[sqlx::test]
async fn only_admins_list_problems_or_mark_them_fixed(db: PgPool) {
    let ada = active_user("ada@example.test", &db).await;
    let (token, _) = token_caller(&ada, &db).await;
    count_at(&db, 0, &token, &too_long()).await;
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let not_permitted = Denied::NotPermitted(Permission::AdministerUsers);
    let key = ApiProblemKey {
        endpoint: "update-profile".to_string(),
        code: "name_too_long".to_string(),
        field: "name".to_string(),
    };

    for caller in [Caller::browser(ada.clone()), token] {
        let listing = list_api_problems(&env, &caller).await.unwrap();
        let fixing = mark_api_problem_fixed(&env, &caller, &key).await.unwrap();
        assert_eq!(listing.err(), Some(ActionError::Denied(not_permitted)));
        assert_eq!(fixing.err(), Some(ActionError::Denied(not_permitted)));
    }
    let admin = admin_caller("fix-admin@example.test", &db).await;
    assert_eq!(listed(&db, &admin).await.len(), 1);
}

#[sqlx::test]
async fn marking_fixed_clears_only_that_signal_and_logs_it(db: PgPool) {
    let admin = admin_caller("clear-admin@example.test", &db).await;
    let ada = active_user("ada@example.test", &db).await;
    let (token, _) = token_caller(&ada, &db).await;
    let bad_json = ProblemSignal::new("update-profile", "invalid_json", None);
    count_at(&db, 0, &token, &too_long()).await;
    count_at(&db, 1, &token, &bad_json).await;
    let app = App::for_tests(db.clone());
    let key = listed(&db, &admin).await[0].key.clone();

    mark_api_problem_fixed(&app.env(None), &admin, &key)
        .await
        .unwrap()
        .unwrap();
    mark_api_problem_fixed(&app.env(None), &admin, &key)
        .await
        .unwrap()
        .unwrap();

    let left: Vec<String> = listed(&db, &admin)
        .await
        .iter()
        .map(|signal| signal.key.subject())
        .collect();
    assert_eq!(left, ["update-profile name_too_long name"]);
    let logged = sqlx::query!("SELECT action, admin_email, subject, target_email FROM admin_log")
        .fetch_all(&db)
        .await
        .unwrap();
    assert_eq!(logged.len(), 1);
    assert_eq!(logged[0].action, "api_problem_fixed");
    assert_eq!(
        logged[0].admin_email.as_deref(),
        Some("clear-admin@example.test")
    );
    assert_eq!(
        logged[0].subject.as_deref(),
        Some("update-profile invalid_json")
    );
    assert_eq!(logged[0].target_email, None);
}

#[sqlx::test]
async fn the_same_error_after_a_fix_starts_a_fresh_count(db: PgPool) {
    let admin = admin_caller("fresh-admin@example.test", &db).await;
    let ada = active_user("ada@example.test", &db).await;
    let (token, _) = token_caller(&ada, &db).await;
    count_at(&db, 0, &token, &too_long()).await;
    count_at(&db, 1, &token, &too_long()).await;
    let app = App::for_tests(db.clone());
    let key = listed(&db, &admin).await[0].key.clone();
    mark_api_problem_fixed(&app.env(None), &admin, &key)
        .await
        .unwrap()
        .unwrap();

    count_at(&db, 9, &token, &too_long()).await;

    let signals = listed(&db, &admin).await;
    assert_eq!(signals[0].errors(), 1);
    assert_eq!(signals[0].first_seen_at, at(9));
}

#[sqlx::test]
async fn a_deleted_accounts_counts_stay_without_naming_it(db: PgPool) {
    let admin = admin_caller("deleted-admin@example.test", &db).await;
    let ada = active_user("ada@example.test", &db).await;
    let bob = active_user("bob@example.test", &db).await;
    let (ada_token, ada_token_id) = token_caller(&ada, &db).await;
    let (bob_token, _) = token_caller(&bob, &db).await;
    count_at(&db, 0, &ada_token, &too_long()).await;
    count_at(&db, 1, &ada_token, &too_long()).await;
    count_at(&db, 2, &bob_token, &too_long()).await;

    crate::user::queries::query_delete_user(ada.id, &db)
        .await
        .unwrap();

    let signal = &listed(&db, &admin).await[0];
    assert_eq!((signal.errors(), signal.accounts()), (3, 2));
    let deleted: Vec<&AccountLine> = signal
        .lines
        .iter()
        .filter(|line| line.account.is_none())
        .collect();
    assert_eq!(deleted.len(), 1);
    assert_eq!(
        (deleted[0].client.as_str(), deleted[0].count),
        (ada_token_id.as_str(), 2)
    );
}

#[sqlx::test]
async fn the_export_holds_only_the_accounts_own_counts(db: PgPool) {
    let ada = active_user("ada@example.test", &db).await;
    let bob = active_user("bob@example.test", &db).await;
    let (ada_token, ada_token_id) = token_caller(&ada, &db).await;
    let (bob_token, _) = token_caller(&bob, &db).await;
    count_at(&db, 0, &ada_token, &too_long()).await;
    count_at(&db, 4, &ada_token, &too_long()).await;
    count_at(&db, 1, &bob_token, &too_long()).await;
    let app = App::for_tests(db.clone());

    let dataset = crate::api_problems::export::api_problems_export(&app.env(None), &ada)
        .await
        .unwrap();

    assert_eq!(dataset.file, "api_problems.csv");
    assert_eq!(
        dataset.columns,
        [
            "endpoint",
            "code",
            "field",
            "client",
            "count",
            "first_seen",
            "last_seen"
        ]
    );
    assert_eq!(
        dataset.rows,
        [[
            "update-profile",
            "name_too_long",
            "name",
            ada_token_id.as_str(),
            "2",
            "2027-01-15T08:00:00Z",
            "2027-01-15T08:04:00Z"
        ]]
    );
}
