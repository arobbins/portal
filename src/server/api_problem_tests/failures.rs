use axum::Router;
use axum::http::{HeaderValue, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;

use super::{call_tool, counted, rename, signal, too_long};
use crate::api::action::ApiAction;
use crate::profile::api::UpdateProfileAction;
use crate::server::oauth_tests::send;
use crate::server::test_tokens::token;
use crate::server::tests::test_app_with;

const SAME_REQUEST_ID: &str = "6d1f8c2e-8f1b-4c7a-9a3e-0b5d2c4e6f80";

#[sqlx::test]
async fn a_server_error_is_counted_on_the_api_and_on_mcp(db: PgPool) {
    let (api, api_client) = token(&db, "api-500@example.test", &["profile:write"], "api").await;
    let (mcp_token, mcp_client) =
        token(&db, "mcp-500@example.test", &["profile:write"], "mcp").await;
    let app = test_app_with(db.clone());
    sqlx::query("ALTER TABLE account_events RENAME TO account_events_gone")
        .execute(&db)
        .await
        .unwrap();
    let rename_tool = call_tool(Some(&mcp_token), "update_profile", json!({ "name": "B" }));

    let over_api = send(&app, rename(Some(&api), "Renamed")).await;
    let over_mcp = send(&app, rename_tool).await;

    assert_eq!(over_api.0, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(over_api.2["code"], "internal_error");
    assert_eq!(over_mcp.0, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(over_mcp.2["error"]["code"], -32603);
    let once = |client: &String| signal(UpdateProfileAction::ID, "internal_error", "", client, 1);
    assert_eq!(counted(&db).await, [&api_client, &mcp_client].map(once));
}

async fn both_answers(app: &Router, api: &str, mcp_token: &str) -> [(StatusCode, Value); 2] {
    let mut tool = call_tool(
        Some(mcp_token),
        "update_profile",
        json!({ "name": too_long() }),
    );
    tool.headers_mut()
        .insert("x-request-id", HeaderValue::from_static(SAME_REQUEST_ID));
    let over_api = send(app, rename(Some(api), &too_long())).await;
    let over_mcp = send(app, tool).await;
    [(over_api.0, over_api.2), (over_mcp.0, over_mcp.2)]
}

#[sqlx::test]
async fn a_count_that_fails_leaves_the_response_as_it_was(db: PgPool) {
    let (api, _) = token(&db, "api-fail@example.test", &["profile:write"], "api").await;
    let (mcp_token, _) = token(&db, "mcp-fail@example.test", &["profile:write"], "mcp").await;
    let app = test_app_with(db.clone());
    let counted_answers = both_answers(&app, &api, &mcp_token).await;

    sqlx::query("ALTER TABLE api_problem_counts RENAME TO api_problem_counts_gone")
        .execute(&db)
        .await
        .unwrap();
    let uncounted_answers = both_answers(&app, &api, &mcp_token).await;

    assert_eq!(counted_answers, uncounted_answers);
    assert_eq!(counted_answers[0].0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(counted_answers[1].1["result"]["isError"], true);
}
