use sqlx::PgPool;
use time::{Duration, OffsetDateTime};

use super::*;
use crate::env::{App, Clock};
use crate::oauth::testing::{REDIRECT_URI, authorize_params, start_request, test_client};
use crate::rate_limit::AUTHORIZATION_STARTS_PER_IP_PER_HOUR;

fn returned_error(started: Started) -> String {
    let Started::ReturnError(url) = started else {
        panic!("expected a redirect with an error, got {started:?}");
    };
    let url = url::Url::parse(&url).unwrap();
    assert!(url.as_str().starts_with(REDIRECT_URI));
    url.query_pairs()
        .find(|(key, _)| key == "error")
        .map(|(_, error)| error.into_owned())
        .unwrap()
}

#[test]
fn unknown_and_admin_only_scopes_are_never_requested() {
    assert_eq!(
        requested_scopes("profile:read test:admin nonsense profile:read billing:write"),
        vec![ApiScope::ProfileRead, ApiScope::BillingWrite]
    );
    assert!(!ApiScope::TestAdmin.offered_by_sign_in());
    assert_eq!(requested_scopes(""), Vec::<ApiScope>::new());
}

#[sqlx::test]
async fn an_unknown_client_or_redirect_is_refused_without_redirecting(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let client = test_client(&db).await;

    let unknown = authorize_params(&env, &PublicIdKind::OAuthClient.generate(), "profile:read");
    assert_eq!(
        start_authorization(&env, &unknown).await.unwrap(),
        Started::Refused(CantConnect::UnknownClient)
    );
    let elsewhere = AuthorizeParams {
        redirect_uri: Some("https://claude.ai/other".to_string()),
        ..authorize_params(&env, &client, "profile:read")
    };
    assert_eq!(
        start_authorization(&env, &elsewhere).await.unwrap(),
        Started::Refused(CantConnect::UnregisteredRedirect)
    );
}

#[sqlx::test]
async fn pkce_s256_and_this_resource_are_required(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let client = test_client(&db).await;
    let valid = authorize_params(&env, &client, "profile:read");

    let plain = AuthorizeParams {
        code_challenge_method: Some("plain".to_string()),
        ..valid.clone()
    };
    let no_challenge = AuthorizeParams {
        code_challenge: None,
        ..valid.clone()
    };
    let other_resource = AuthorizeParams {
        resource: Some("https://elsewhere.test/mcp".to_string()),
        ..valid.clone()
    };
    let implicit = AuthorizeParams {
        response_type: Some("token".to_string()),
        ..valid.clone()
    };
    let start = async |params| start_authorization(&env, &params).await.unwrap();

    assert_eq!(returned_error(start(plain).await), "invalid_request");
    assert_eq!(returned_error(start(no_challenge).await), "invalid_request");
    assert_eq!(
        returned_error(start(other_resource).await),
        "invalid_target"
    );
    assert_eq!(
        returned_error(start(implicit).await),
        "unsupported_response_type"
    );
    assert!(matches!(start(valid).await, Started::Request(_)));
}

#[sqlx::test]
async fn without_a_resource_the_request_is_for_this_apps_mcp_url(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let client = test_client(&db).await;
    let no_resource = AuthorizeParams {
        resource: None,
        ..authorize_params(&env, &client, "profile:read")
    };

    assert!(matches!(
        start_authorization(&env, &no_resource).await.unwrap(),
        Started::Request(_)
    ));
}

#[test]
fn offline_access_is_accepted_and_never_shown() {
    assert_eq!(
        requested_scopes("profile:read offline_access"),
        vec![ApiScope::ProfileRead]
    );
}

async fn loopback_client(db: &PgPool, redirect_uris: &[&str]) -> String {
    let client_id = PublicIdKind::OAuthClient.generate();
    let uris: Vec<String> = redirect_uris.iter().map(|uri| uri.to_string()).collect();
    let client = crate::oauth::queries::NewClient {
        client_id: &client_id,
        name: "Agent",
        redirect_uris: &uris,
        fetched_at: None,
    };
    crate::oauth::queries::query_insert_client(&client, db)
        .await
        .unwrap();
    client_id
}

#[sqlx::test]
async fn a_loopback_redirect_matches_on_any_port(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let client = loopback_client(
        &db,
        &[
            "http://127.0.0.1/callback",
            "http://localhost:33418/cb?x=1",
            "http://[::1]/cb",
            "https://claude.ai/cb",
        ],
    )
    .await;
    let start = async |uri: &str| {
        let params = AuthorizeParams {
            redirect_uri: Some(uri.to_string()),
            ..authorize_params(&env, &client, "profile:read")
        };
        start_authorization(&env, &params).await.unwrap()
    };

    for accepted in [
        "http://127.0.0.1:53124/callback",
        "http://127.0.0.1/callback",
        "http://localhost:9000/cb?x=1",
        "http://[::1]:8080/cb",
        "https://claude.ai/cb",
    ] {
        let Started::Request(request) = start(accepted).await else {
            panic!("{accepted} should match");
        };
        let stored = live_request(&env, &request).await.unwrap().unwrap();
        assert_eq!(stored.redirect_uri, accepted);
    }
    for refused in [
        "http://127.0.0.1:53124/other",
        "http://localhost:53124/callback",
        "https://127.0.0.1:53124/callback",
        "http://127.0.0.1:53124/callback?x=1",
        "http://localhost:9000/cb?x=2",
        "http://localhost:9000/cb?x=1#fragment",
        "https://claude.ai:8443/cb",
    ] {
        assert_eq!(
            start(refused).await,
            Started::Refused(CantConnect::UnregisteredRedirect),
            "{refused}"
        );
    }
}

async fn stored_requests(db: &PgPool) -> i64 {
    sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM oauth_requests"#)
        .fetch_one(db)
        .await
        .unwrap()
}

#[sqlx::test]
async fn starting_authorization_is_limited_per_ip_and_stores_nothing_over_it(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(Some("203.0.113.40".parse().unwrap()));
    let client = test_client(&db).await;
    let params = authorize_params(&env, &client, "profile:read");

    for _ in 0..AUTHORIZATION_STARTS_PER_IP_PER_HOUR {
        let started = start_authorization(&env, &params).await.unwrap();
        assert!(matches!(started, Started::Request(_)));
    }
    let before = stored_requests(&db).await;
    assert_eq!(
        start_authorization(&env, &params).await.unwrap(),
        Started::Refused(CantConnect::TooManyRequests)
    );
    assert_eq!(stored_requests(&db).await, before);
    let elsewhere = app.env(Some("203.0.113.41".parse().unwrap()));
    let started = start_authorization(&elsewhere, &params).await.unwrap();
    assert!(matches!(started, Started::Request(_)));
    assert_eq!(AUTHORIZATION_STARTS_PER_IP_PER_HOUR, 30);
}

#[sqlx::test]
async fn a_request_expires_ten_minutes_after_it_was_last_used(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let client = test_client(&db).await;
    let request = start_request(&env, &client, "profile:read").await;
    let moved = |minutes| App {
        clock: Clock::Fixed(OffsetDateTime::now_utc() + Duration::minutes(minutes)),
        ..app.clone()
    };

    let eight = moved(8);
    assert!(
        live_request(&eight.env(None), &request)
            .await
            .unwrap()
            .is_some()
    );
    keep_request_alive(&eight.env(None), &request)
        .await
        .unwrap();
    let sixteen = moved(16);
    assert!(
        live_request(&sixteen.env(None), &request)
            .await
            .unwrap()
            .is_some()
    );
    let thirty = moved(30);
    assert!(
        live_request(&thirty.env(None), &request)
            .await
            .unwrap()
            .is_none()
    );
    keep_request_alive(&thirty.env(None), &request)
        .await
        .unwrap();
    assert!(
        live_request(&thirty.env(None), &request)
            .await
            .unwrap()
            .is_none()
    );
}
