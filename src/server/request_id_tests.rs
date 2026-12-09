use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;

use super::api_problem_tests::{call_tool, too_long};
use super::oauth_tests::send;
use super::test_tokens::token;
use super::tests::test_app_with;

const CLIENT_UUID: &str = "6d1f8c2e-8f1b-4c7a-9a3e-0b5d2c4e6f80";

fn request_id(headers: &HeaderMap) -> &str {
    headers["x-request-id"].to_str().unwrap()
}

async fn mcp_writer(db: &PgPool, email: &str) -> String {
    token(db, email, &["profile:write"], "mcp").await.0
}

#[sqlx::test]
async fn a_tool_problem_names_the_request_id_of_its_call(db: PgPool) {
    let token = mcp_writer(&db, "request-id@example.test").await;
    let app = test_app_with(db);
    let rename = call_tool(
        Some(&token),
        "update_profile",
        json!({ "name": too_long() }),
    );

    let (_, headers, body) = send(&app, rename).await;

    let text = body["result"]["content"][0]["text"].as_str().unwrap();
    let problem: Value = serde_json::from_str(text).unwrap();
    assert_eq!(problem["code"], "name_too_long");
    assert_eq!(problem["request_id"], request_id(&headers));
}

#[sqlx::test]
async fn a_server_error_names_the_request_id_of_its_call(db: PgPool) {
    let token = mcp_writer(&db, "request-id-500@example.test").await;
    let app = test_app_with(db.clone());
    sqlx::query("ALTER TABLE account_events RENAME TO account_events_gone")
        .execute(&db)
        .await
        .unwrap();
    let rename = call_tool(Some(&token), "update_profile", json!({ "name": "B" }));

    let (_, headers, body) = send(&app, rename).await;

    assert_eq!(body["error"]["code"], -32603);
    assert_eq!(body["error"]["data"]["request_id"], request_id(&headers));
}

#[sqlx::test]
async fn a_failed_token_lookup_is_an_mcp_error_with_the_request_id(db: PgPool) {
    let token = mcp_writer(&db, "lookup-500@example.test").await;
    let app = test_app_with(db.clone());
    sqlx::query("ALTER TABLE api_tokens RENAME TO api_tokens_gone")
        .execute(&db)
        .await
        .unwrap();

    let (status, headers, body) =
        send(&app, call_tool(Some(&token), "get_profile", json!({}))).await;

    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body["error"]["code"], -32603);
    assert_eq!(body["error"]["data"]["request_id"], request_id(&headers));
}

#[sqlx::test]
async fn a_client_request_id_is_kept_only_when_it_is_a_uuid(db: PgPool) {
    let app = test_app_with(db);
    let sent = |id: &str| {
        Request::get("/healthz")
            .header("x-request-id", id)
            .body(Body::empty())
            .unwrap()
    };

    let (_, kept, _) = send(&app, sent(CLIENT_UUID)).await;
    let (_, replaced, _) = send(&app, sent("my-trace-42")).await;

    assert_eq!(request_id(&kept), CLIENT_UUID);
    assert_ne!(request_id(&replaced), "my-trace-42");
    assert!(uuid::Uuid::parse_str(request_id(&replaced)).is_ok());
}
