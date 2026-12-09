use axum::http::HeaderMap;
use serde_json::{Value, json};
use sqlx::PgPool;

use super::api_problem_tests::{call_tool, too_long};
use super::oauth_tests::send;
use super::test_tokens::token;
use super::tests::test_app_with;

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
