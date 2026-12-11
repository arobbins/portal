use std::sync::Arc;

use sqlx::PgPool;
use time::{Duration, OffsetDateTime};

use super::*;
use crate::api::scope::ApiScope;
use crate::env::{App, Clock};
use crate::oauth::access::app_caller;
use crate::oauth::revoke::revoke_token;
use crate::oauth::testing::{
    app_still_works, approve, code_exchange, connect_test_app, refresh_request, start_request,
    test_client,
};
use crate::rate_limit::{
    TOKEN_REQUESTS_PER_CLIENT_AND_IP_PER_MINUTE, TOKEN_REQUESTS_PER_IP_PER_MINUTE,
};
use crate::user::model::User;
use crate::user::testing::active_user;

fn at(app: &App, moment: OffsetDateTime) -> App {
    App {
        clock: Clock::Fixed(moment),
        ..app.clone()
    }
}

async fn connections(db: &PgPool) -> i64 {
    sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM oauth_connections"#)
        .fetch_one(db)
        .await
        .unwrap()
}

#[sqlx::test]
async fn a_code_works_once_with_the_right_verifier_and_resource(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let user = active_user("code@example.test", &db).await;
    let client = test_client(&db).await;

    let request = start_request(&env, &client, "profile:read").await;
    let code = approve(&env, &user, &request, &[ApiScope::ProfileRead]).await;
    let wrong_verifier = TokenRequest {
        code_verifier: Some("not-the-verifier-not-the-verifier-not-the-verifier".to_string()),
        ..code_exchange(&env, &client, &code)
    };
    assert_eq!(
        issue_tokens(&env, &wrong_verifier).await.unwrap().err(),
        Some(TokenProblem::InvalidGrant)
    );
    assert_eq!(
        issue_tokens(&env, &code_exchange(&env, &client, &code))
            .await
            .unwrap()
            .err(),
        Some(TokenProblem::InvalidGrant),
        "a code is spent by the first attempt"
    );

    let request = start_request(&env, &client, "profile:read").await;
    let code = approve(&env, &user, &request, &[ApiScope::ProfileRead]).await;
    let wrong_resource = TokenRequest {
        resource: Some("https://elsewhere.test/mcp".to_string()),
        ..code_exchange(&env, &client, &code)
    };
    assert_eq!(
        issue_tokens(&env, &wrong_resource).await.unwrap().err(),
        Some(TokenProblem::InvalidGrant)
    );
    let tokens = issue_tokens(&env, &code_exchange(&env, &client, &code))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(tokens.scope, "profile:read");
    assert_eq!(tokens.expires_in, 3600);
    assert!(
        issue_tokens(&env, &code_exchange(&env, &client, &code))
            .await
            .unwrap()
            .is_err()
    );
}

#[sqlx::test]
async fn exchanges_and_refreshes_without_a_resource_are_for_this_apps_mcp_url(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let user = active_user("no-resource@example.test", &db).await;
    let client = test_client(&db).await;
    let request = start_request(&env, &client, "profile:read").await;
    let code = approve(&env, &user, &request, &[ApiScope::ProfileRead]).await;

    let exchange = TokenRequest {
        resource: None,
        ..code_exchange(&env, &client, &code)
    };
    let tokens = issue_tokens(&env, &exchange).await.unwrap().unwrap();
    let refresh = TokenRequest {
        resource: None,
        ..refresh_request(&env, &client, &tokens.refresh_token)
    };
    let refreshed = issue_tokens(&env, &refresh).await.unwrap().unwrap();

    assert!(app_still_works(&app, &refreshed).await);
    let elsewhere = TokenRequest {
        resource: Some("https://elsewhere.test/mcp".to_string()),
        ..refresh_request(&env, &client, &refreshed.refresh_token)
    };
    assert_eq!(
        issue_tokens(&env, &elsewhere).await.unwrap().err(),
        Some(TokenProblem::InvalidGrant)
    );
}

#[sqlx::test]
async fn a_code_approved_before_the_account_was_disabled_issues_nothing(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let user = active_user("disabled-code@example.test", &db).await;
    let client = test_client(&db).await;
    let request = start_request(&env, &client, "profile:read").await;
    let code = approve(&env, &user, &request, &[ApiScope::ProfileRead]).await;
    crate::user::queries::query_disable_user(user.id, OffsetDateTime::now_utc(), &db)
        .await
        .unwrap();

    let outcome = issue_tokens(&env, &code_exchange(&env, &client, &code))
        .await
        .unwrap();

    assert_eq!(outcome.err(), Some(TokenProblem::InvalidGrant));
    let tokens = sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM oauth_tokens"#)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(tokens, 0);
}

#[sqlx::test]
async fn a_code_needs_the_same_redirect_uri_it_was_issued_for(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let user = active_user("redirect@example.test", &db).await;
    let client = test_client(&db).await;

    for redirect_uri in [None, Some("https://claude.ai/elsewhere".to_string())] {
        let request = start_request(&env, &client, "profile:read").await;
        let code = approve(&env, &user, &request, &[ApiScope::ProfileRead]).await;
        let exchange = TokenRequest {
            redirect_uri: redirect_uri.clone(),
            ..code_exchange(&env, &client, &code)
        };
        assert_eq!(
            issue_tokens(&env, &exchange).await.unwrap().err(),
            Some(TokenProblem::InvalidGrant),
            "{redirect_uri:?}"
        );
    }
}

#[sqlx::test]
async fn codes_expire_after_ten_minutes(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let user = active_user("late@example.test", &db).await;
    let client = test_client(&db).await;
    let request = start_request(&env, &client, "profile:read").await;
    let code = approve(&env, &user, &request, &[ApiScope::ProfileRead]).await;

    let later = at(
        &app,
        OffsetDateTime::now_utc() + CODE_LIFETIME + Duration::seconds(5),
    );
    let exchange = code_exchange(&later.env(None), &client, &code);
    assert_eq!(
        issue_tokens(&later.env(None), &exchange)
            .await
            .unwrap()
            .err(),
        Some(TokenProblem::InvalidGrant)
    );
}

#[sqlx::test]
async fn a_code_is_refused_at_exactly_ten_minutes(db: PgPool) {
    let issued_at = OffsetDateTime::now_utc().replace_nanosecond(0).unwrap();
    let app = at(&App::for_tests(db.clone()), issued_at);
    let env = app.env(None);
    let user = active_user("boundary@example.test", &db).await;
    let client = test_client(&db).await;
    let exchange_at = async |code: &str, age: Duration| {
        let later = at(&app, issued_at + age);
        let exchange = code_exchange(&later.env(None), &client, code);
        issue_tokens(&later.env(None), &exchange)
            .await
            .unwrap()
            .err()
    };

    let request = start_request(&env, &client, "profile:read").await;
    let code = approve(&env, &user, &request, &[ApiScope::ProfileRead]).await;
    assert_eq!(
        exchange_at(&code, CODE_LIFETIME).await,
        Some(TokenProblem::InvalidGrant)
    );

    let request = start_request(&env, &client, "profile:read").await;
    let code = approve(&env, &user, &request, &[ApiScope::ProfileRead]).await;
    assert_eq!(
        exchange_at(&code, CODE_LIFETIME - Duration::seconds(1)).await,
        None
    );
}

#[sqlx::test]
async fn access_tokens_last_an_hour_and_refresh_tokens_thirty_idle_days(db: PgPool) {
    let app = App::for_tests(db.clone());
    let user = active_user("expiry@example.test", &db).await;
    let (client, tokens) = connect_test_app(&app, &user, &[ApiScope::ProfileRead]).await;
    let now = OffsetDateTime::now_utc();

    let in_time = now + Duration::minutes(59);
    let too_late = now + Duration::minutes(61);
    assert!(
        app_caller(&tokens.access_token, in_time, &db)
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        app_caller(&tokens.access_token, too_late, &db)
            .await
            .unwrap()
            .is_none()
    );

    let lapsed = at(&app, now + Duration::days(31));
    let refresh = refresh_request(&lapsed.env(None), &client, &tokens.refresh_token);
    assert_eq!(
        issue_tokens(&lapsed.env(None), &refresh)
            .await
            .unwrap()
            .err(),
        Some(TokenProblem::InvalidGrant)
    );
    let used = at(&app, now + Duration::days(29));
    let refresh = refresh_request(&used.env(None), &client, &tokens.refresh_token);
    assert!(
        issue_tokens(&used.env(None), &refresh)
            .await
            .unwrap()
            .is_ok()
    );
}

async fn refresh_at(
    app: &App,
    moment: OffsetDateTime,
    client: &str,
    token: &str,
) -> Outcome<TokenResponse, TokenProblem> {
    let moved = at(app, moment);
    let env = moved.env(None);
    issue_tokens(&env, &refresh_request(&env, client, token)).await
}

async fn gets_in(token: &TokenResponse, moment: OffsetDateTime, db: &PgPool) -> bool {
    app_caller(&token.access_token, moment, db)
        .await
        .unwrap()
        .is_some()
}

#[sqlx::test]
async fn reusing_a_replaced_refresh_token_disconnects_the_app(db: PgPool) {
    let app = App::for_tests(db.clone());
    let user = active_user("rotate@example.test", &db).await;
    let (client, first) = connect_test_app(&app, &user, &[ApiScope::ProfileRead]).await;
    let now = OffsetDateTime::now_utc();

    let second = refresh_at(&app, now, &client, &first.refresh_token)
        .await
        .unwrap()
        .unwrap();
    assert!(!gets_in(&first, now, &db).await);
    assert!(gets_in(&second, now, &db).await);

    let later = now + Duration::seconds(11);
    let reused = refresh_at(&app, later, &client, &first.refresh_token).await;
    assert_eq!(reused.unwrap().err(), Some(TokenProblem::InvalidGrant));
    assert!(!gets_in(&second, later, &db).await);
    let again = refresh_at(&app, later, &client, &second.refresh_token).await;
    assert_eq!(again.unwrap().err(), Some(TokenProblem::InvalidGrant));
    assert_eq!(connections(&db).await, 0);
}

#[sqlx::test]
async fn a_replaced_refresh_token_retried_within_ten_seconds_keeps_the_app(db: PgPool) {
    let app = App::for_tests(db.clone());
    let user = active_user("retry@example.test", &db).await;
    let (client, first) = connect_test_app(&app, &user, &[ApiScope::ProfileRead]).await;
    let now = OffsetDateTime::now_utc();
    let second = refresh_at(&app, now, &client, &first.refresh_token)
        .await
        .unwrap()
        .unwrap();

    let retry = now + Duration::seconds(5);
    let retried = refresh_at(&app, retry, &client, &first.refresh_token).await;
    assert_eq!(retried.unwrap().err(), Some(TokenProblem::InvalidGrant));
    assert!(gets_in(&second, retry, &db).await);
    assert_eq!(connections(&db).await, 1);
    let third = refresh_at(&app, retry, &client, &second.refresh_token).await;
    assert!(third.unwrap().is_ok());
}

#[sqlx::test]
async fn the_retry_window_closes_at_exactly_ten_seconds(db: PgPool) {
    let app = App::for_tests(db.clone());
    let user = active_user("retry-edge@example.test", &db).await;
    let (client, first) = connect_test_app(&app, &user, &[ApiScope::ProfileRead]).await;
    let now = OffsetDateTime::now_utc();
    refresh_at(&app, now, &client, &first.refresh_token)
        .await
        .unwrap()
        .unwrap();

    let edge = now + REFRESH_REUSE_GRACE;
    let reused = refresh_at(&app, edge, &client, &first.refresh_token).await;
    assert_eq!(reused.unwrap().err(), Some(TokenProblem::InvalidGrant));
    assert_eq!(connections(&db).await, 0);
}

async fn lose_every_replace_race(db: &PgPool) {
    sqlx::raw_sql(
        "CREATE FUNCTION test_lose_race() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RETURN NULL; END $$; CREATE TRIGGER test_lose_race BEFORE UPDATE ON oauth_tokens FOR EACH ROW EXECUTE FUNCTION test_lose_race();",
    )
    .execute(db)
    .await
    .unwrap();
}

#[sqlx::test]
async fn a_refresh_that_loses_the_race_to_replace_its_token_keeps_the_app(db: PgPool) {
    let app = App::for_tests(db.clone());
    let user = active_user("race@example.test", &db).await;
    let (client, tokens) = connect_test_app(&app, &user, &[ApiScope::ProfileRead]).await;

    lose_every_replace_race(&db).await;
    assert_eq!(
        refresh_with(&app, &client, &tokens.refresh_token).await,
        Some(TokenProblem::InvalidGrant)
    );
    assert_eq!(connections(&db).await, 1);
    assert!(app_still_works(&app, &tokens).await);
}

#[sqlx::test]
async fn a_refresh_token_only_works_for_its_own_client(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let user = active_user("owner@example.test", &db).await;
    let (_, tokens) = connect_test_app(&app, &user, &[ApiScope::ProfileRead]).await;
    let other = test_client(&db).await;

    let stolen = issue_tokens(&env, &refresh_request(&env, &other, &tokens.refresh_token)).await;
    assert_eq!(stolen.unwrap().err(), Some(TokenProblem::InvalidGrant));
    revoke_token(&env, &tokens.refresh_token, &other)
        .await
        .unwrap();
    assert_eq!(connections(&db).await, 1);
}

#[sqlx::test]
async fn revoking_either_token_ends_the_connection(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let user = active_user("revoke@example.test", &db).await;
    let (client, tokens) = connect_test_app(&app, &user, &[ApiScope::ProfileRead]).await;

    revoke_token(&env, &tokens.access_token, &client)
        .await
        .unwrap();
    assert_eq!(connections(&db).await, 0);
    let refresh = issue_tokens(&env, &refresh_request(&env, &client, &tokens.refresh_token)).await;
    assert_eq!(refresh.unwrap().err(), Some(TokenProblem::InvalidGrant));
    revoke_token(&env, "wsr_garbage", &client).await.unwrap();
}

#[sqlx::test]
async fn the_token_endpoint_is_limited_per_client_and_ip(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(Some("203.0.113.5".parse().unwrap()));
    let client = test_client(&db).await;
    let request = refresh_request(&env, &client, "wsr_unknown");

    for _ in 0..TOKEN_REQUESTS_PER_CLIENT_AND_IP_PER_MINUTE {
        assert_eq!(
            issue_tokens(&env, &request).await.unwrap().err(),
            Some(TokenProblem::InvalidGrant)
        );
    }
    assert_eq!(
        issue_tokens(&env, &request).await.unwrap().err(),
        Some(TokenProblem::TooManyRequests)
    );
    let elsewhere = app.env(Some("198.51.100.9".parse().unwrap()));
    assert_eq!(
        issue_tokens(&elsewhere, &request).await.unwrap().err(),
        Some(TokenProblem::InvalidGrant),
        "the same client from another address has its own budget"
    );
    assert_eq!(TOKEN_REQUESTS_PER_CLIENT_AND_IP_PER_MINUTE, 60);
}

#[sqlx::test]
async fn made_up_client_ids_from_one_address_share_a_ceiling(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(Some("203.0.113.6".parse().unwrap()));
    let made_up =
        |number: u32| refresh_request(&env, &format!("cli_made_up_{number}"), "wsr_unknown");

    for number in 0..TOKEN_REQUESTS_PER_IP_PER_MINUTE {
        let answer = issue_tokens(&env, &made_up(number)).await.unwrap().err();
        assert_ne!(answer, Some(TokenProblem::TooManyRequests), "{number}");
    }

    assert_eq!(
        issue_tokens(&env, &made_up(TOKEN_REQUESTS_PER_IP_PER_MINUTE))
            .await
            .unwrap()
            .err(),
        Some(TokenProblem::TooManyRequests)
    );
}

#[test]
fn pkce_uses_s256_base64url_without_padding() {
    assert_eq!(
        challenge_of("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
}

async fn connect_again(app: &App, user: &Arc<User>, client: &str) -> TokenResponse {
    let env = app.env(None);
    let request = start_request(&env, client, "profile:read profile:write").await;
    let scopes = [ApiScope::ProfileRead, ApiScope::ProfileWrite];
    let code = approve(&env, user, &request, &scopes).await;
    issue_tokens(&env, &code_exchange(&env, client, &code))
        .await
        .unwrap()
        .unwrap()
}

async fn refresh_with(app: &App, client: &str, token: &str) -> Option<TokenProblem> {
    let env = app.env(None);
    issue_tokens(&env, &refresh_request(&env, client, token))
        .await
        .unwrap()
        .err()
}

#[sqlx::test]
async fn reconnecting_revokes_every_earlier_token_and_keeps_the_connection(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let user = active_user("again@example.test", &db).await;
    let (client, first) = connect_test_app(&app, &user, &[ApiScope::ProfileRead]).await;
    let refreshed = issue_tokens(&env, &refresh_request(&env, &client, &first.refresh_token))
        .await
        .unwrap()
        .unwrap();

    let current = connect_again(&app, &user, &client).await;

    assert!(!app_still_works(&app, &first).await);
    assert!(!app_still_works(&app, &refreshed).await);
    for earlier in [&first.refresh_token, &refreshed.refresh_token] {
        assert_eq!(
            refresh_with(&app, &client, earlier).await,
            Some(TokenProblem::InvalidGrant)
        );
    }
    assert_eq!(connections(&db).await, 1);
    assert!(app_still_works(&app, &current).await);
    assert_eq!(current.scope, "profile:read profile:write");
    assert_eq!(
        refresh_with(&app, &client, &current.refresh_token).await,
        None
    );
}

#[sqlx::test]
async fn reconnecting_revokes_an_earlier_approvals_unused_code(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let user = active_user("unused-code@example.test", &db).await;
    let client = test_client(&db).await;
    let request = start_request(&env, &client, "profile:read").await;
    let earlier = approve(&env, &user, &request, &[ApiScope::ProfileRead]).await;

    let current = connect_again(&app, &user, &client).await;

    assert_eq!(
        issue_tokens(&env, &code_exchange(&env, &client, &earlier))
            .await
            .unwrap()
            .err(),
        Some(TokenProblem::InvalidGrant)
    );
    assert!(app_still_works(&app, &current).await);
    assert_eq!(connections(&db).await, 1);
}

async fn block_new_refresh_tokens(db: &PgPool) {
    sqlx::query!(
        "ALTER TABLE oauth_tokens ADD CONSTRAINT test_no_new_refresh CHECK (kind <> 'refresh' OR replaced_at IS NOT NULL) NOT VALID"
    )
    .execute(db)
    .await
    .unwrap();
}

async fn allow_new_refresh_tokens(db: &PgPool) {
    sqlx::query!("ALTER TABLE oauth_tokens DROP CONSTRAINT test_no_new_refresh")
        .execute(db)
        .await
        .unwrap();
}

#[sqlx::test]
async fn a_code_exchange_that_fails_part_way_changes_nothing(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let user = active_user("atomic-code@example.test", &db).await;
    let client = test_client(&db).await;
    let request = start_request(&env, &client, "profile:read").await;
    let code = approve(&env, &user, &request, &[ApiScope::ProfileRead]).await;

    block_new_refresh_tokens(&db).await;
    let failed = issue_tokens(&env, &code_exchange(&env, &client, &code)).await;
    assert!(failed.is_err());
    allow_new_refresh_tokens(&db).await;

    let tokens = issue_tokens(&env, &code_exchange(&env, &client, &code))
        .await
        .unwrap()
        .unwrap();
    assert!(app_still_works(&app, &tokens).await);
}

#[sqlx::test]
async fn a_refresh_that_fails_part_way_changes_nothing(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let user = active_user("atomic-refresh@example.test", &db).await;
    let (client, tokens) = connect_test_app(&app, &user, &[ApiScope::ProfileRead]).await;

    block_new_refresh_tokens(&db).await;
    let failed = issue_tokens(&env, &refresh_request(&env, &client, &tokens.refresh_token)).await;
    assert!(failed.is_err());
    allow_new_refresh_tokens(&db).await;

    assert!(app_still_works(&app, &tokens).await);
    assert_eq!(
        refresh_with(&app, &client, &tokens.refresh_token).await,
        None
    );
    assert_eq!(connections(&db).await, 1);
}

async fn set_disabled(db: &PgPool, user: &User, disabled: bool) {
    sqlx::query!(
        "UPDATE users SET disabled_at = CASE WHEN $2 THEN now() END WHERE id = $1",
        user.id.get(),
        disabled,
    )
    .execute(db)
    .await
    .unwrap();
}

#[sqlx::test]
async fn refreshing_while_disabled_is_refused_and_keeps_the_connection(db: PgPool) {
    let app = App::for_tests(db.clone());
    let user = active_user("paused-refresh@example.test", &db).await;
    let (client, tokens) = connect_test_app(&app, &user, &[ApiScope::ProfileRead]).await;

    set_disabled(&db, &user, true).await;
    assert_eq!(
        refresh_with(&app, &client, &tokens.refresh_token).await,
        Some(TokenProblem::InvalidGrant)
    );
    assert_eq!(connections(&db).await, 1);

    set_disabled(&db, &user, false).await;
    assert!(app_still_works(&app, &tokens).await);
    assert_eq!(
        refresh_with(&app, &client, &tokens.refresh_token).await,
        None
    );
    assert_eq!(connections(&db).await, 1);
}

#[sqlx::test]
async fn an_unknown_grant_type_is_unsupported(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let client = test_client(&db).await;

    let request = TokenRequest {
        grant_type: Some("password".to_string()),
        ..refresh_request(&env, &client, "wsr_unused")
    };
    assert_eq!(
        issue_tokens(&env, &request).await.unwrap().err(),
        Some(TokenProblem::UnsupportedGrantType)
    );
}

#[sqlx::test]
async fn a_token_request_missing_a_required_field_is_an_invalid_request(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let client = test_client(&db).await;
    let incomplete = [
        TokenRequest {
            client_id: None,
            ..code_exchange(&env, &client, "wsc_unused")
        },
        TokenRequest {
            code: None,
            ..code_exchange(&env, &client, "wsc_unused")
        },
        TokenRequest {
            code_verifier: None,
            ..code_exchange(&env, &client, "wsc_unused")
        },
        TokenRequest {
            refresh_token: None,
            ..refresh_request(&env, &client, "wsr_unused")
        },
    ];

    for request in incomplete {
        assert_eq!(
            issue_tokens(&env, &request).await.unwrap().err(),
            Some(TokenProblem::InvalidRequest),
            "{request:?}"
        );
    }
    assert_eq!(connections(&db).await, 0);
}
