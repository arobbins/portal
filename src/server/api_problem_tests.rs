use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;

use super::oauth_tests::send;
use super::tests::test_app_with;
use crate::api::action::ApiAction;
use crate::api_tokens::testing::issue_token;
use crate::profile::api::UpdateProfileAction;
use crate::routes::MCP_PATH;
use crate::user::testing::active_user;

const MADE_UP_TOOL: &str = "summon_the_admin_secret_tool";
const JSON: &str = "application/json";

type Counted = (String, String, String, String, i64);

async fn counted(db: &PgPool) -> Vec<Counted> {
    sqlx::query!("SELECT endpoint, code, field, client, count FROM api_problem_counts ORDER BY id")
        .fetch_all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|row| (row.endpoint, row.code, row.field, row.client, row.count))
        .collect()
}

fn signal(endpoint: &str, code: &str, field: &str, client: &str, count: i64) -> Counted {
    let text = |value: &str| value.to_string();
    (text(endpoint), text(code), text(field), text(client), count)
}

async fn token(db: &PgPool, email: &str, scopes: &[&str], audience: &str) -> (String, String) {
    let user = active_user(email, db).await;
    let token = issue_token(user.id, scopes, time::Duration::days(1), db).await;
    sqlx::query!(
        "UPDATE api_tokens SET audience = $1 WHERE id = $2",
        audience,
        token.id.get()
    )
    .execute(db)
    .await
    .unwrap();
    (token.raw, token.public_id)
}

fn patch_me(token: Option<&str>, content_type: &str, body: impl Into<Body>) -> Request<Body> {
    let mut request = Request::patch(UpdateProfileAction::PATH)
        .header("host", "localhost")
        .header("content-type", content_type);
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    request.body(body.into()).unwrap()
}

fn rename(token: Option<&str>, name: &str) -> Request<Body> {
    patch_me(token, JSON, json!({ "name": name }).to_string())
}

fn too_long() -> String {
    "A".repeat(crate::user::name::MAX_NAME_LENGTH + 1)
}

fn mcp(token: Option<&str>, body: Value) -> Request<Body> {
    let mut request = Request::post(MCP_PATH)
        .header("host", "localhost")
        .header("content-type", JSON);
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    request.body(Body::from(body.to_string())).unwrap()
}

fn call_tool(token: Option<&str>, name: &str, arguments: Value) -> Request<Body> {
    let params = json!({ "name": name, "arguments": arguments });
    mcp(
        token,
        json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params }),
    )
}

async fn events(db: &PgPool) -> i64 {
    sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM account_events"#)
        .fetch_one(db)
        .await
        .unwrap()
}

#[sqlx::test]
async fn an_api_problem_is_counted_per_response_without_changing_it(db: PgPool) {
    let (raw, client) = token(&db, "named@example.test", &["profile:write"], "api").await;
    let app = test_app_with(db.clone());
    let before = events(&db).await;

    let first = send(&app, rename(Some(&raw), &too_long())).await;
    let second = send(&app, rename(Some(&raw), &too_long())).await;

    assert_eq!(first.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!((first.0, &first.2), (second.0, &second.2));
    assert_eq!(first.2["code"], "name_too_long");
    let expected = signal(UpdateProfileAction::ID, "name_too_long", "name", &client, 2);
    assert_eq!(counted(&db).await, [expected]);
    assert_eq!(events(&db).await, before);
}

#[sqlx::test]
async fn bad_bodies_are_counted_without_a_field(db: PgPool) {
    let (raw, client) = token(&db, "bodies@example.test", &["profile:write"], "api").await;
    let app = test_app_with(db.clone());
    let huge = json!({ "name": "a".repeat(70 * 1024) }).to_string();

    let not_json = send(&app, patch_me(Some(&raw), "text/plain", "name")).await;
    let broken = send(&app, patch_me(Some(&raw), JSON, "name: Ada")).await;
    let too_large = send(&app, patch_me(Some(&raw), JSON, huge)).await;

    assert_eq!(not_json.0, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_eq!(broken.0, StatusCode::BAD_REQUEST);
    assert_eq!(too_large.0, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(
        counted(&db).await,
        [
            signal(
                UpdateProfileAction::ID,
                "unsupported_media_type",
                "",
                &client,
                1
            ),
            signal(UpdateProfileAction::ID, "invalid_json", "", &client, 1),
            signal(UpdateProfileAction::ID, "body_too_large", "", &client, 1),
        ]
    );
}

#[sqlx::test]
async fn refused_and_anonymous_requests_are_not_counted(db: PgPool) {
    let (reader, _) = token(&db, "reader@example.test", &["profile:read"], "api").await;
    let (mcp_reader, _) = token(&db, "mcp-read@example.test", &["profile:read"], "mcp").await;
    let app = test_app_with(db.clone());
    let unknown_path = Request::get(format!("{}-not-here", UpdateProfileAction::PATH))
        .header("host", "localhost")
        .header("authorization", format!("Bearer {reader}"))
        .body(Body::empty())
        .unwrap();
    let unknown_method = json!({ "jsonrpc": "2.0", "id": 1, "method": "prompts/list" });

    let no_scope = send(&app, rename(Some(&reader), &too_long())).await;
    let no_token = send(&app, rename(None, &too_long())).await;
    let bad_token = send(&app, rename(Some("wsk_nope"), "A")).await;
    let tool_no_scope = call_tool(Some(&mcp_reader), "update_profile", json!({ "name": "A" }));
    let tool_no_scope = send(&app, tool_no_scope).await;
    send(&app, unknown_path).await;
    send(&app, call_tool(None, MADE_UP_TOOL, json!({}))).await;
    send(&app, mcp(Some(&mcp_reader), unknown_method)).await;

    assert_eq!(no_scope.0, StatusCode::FORBIDDEN);
    assert_eq!(no_token.0, StatusCode::UNAUTHORIZED);
    assert_eq!(bad_token.0, StatusCode::UNAUTHORIZED);
    assert_eq!(tool_no_scope.2["result"]["isError"], true);
    assert_eq!(counted(&db).await, []);
}

#[sqlx::test]
async fn mcp_problems_count_under_the_operation_id(db: PgPool) {
    let (raw, client) = token(&db, "mcp@example.test", &["profile:write"], "mcp").await;
    let app = test_app_with(db.clone());
    let update = |arguments| call_tool(Some(&raw), "update_profile", arguments);

    let rejected = send(&app, update(json!({ "name": too_long() }))).await;
    let unknown = send(&app, call_tool(Some(&raw), MADE_UP_TOOL, json!({}))).await;
    let misspelt = send(&app, update(json!({ "nmae": "A" }))).await;

    assert_eq!(rejected.2["result"]["isError"], true);
    assert_eq!(unknown.2["error"]["code"], -32602);
    assert_eq!(misspelt.2["error"]["code"], -32602);
    assert_eq!(
        counted(&db).await,
        [
            signal(UpdateProfileAction::ID, "name_too_long", "name", &client, 1),
            signal("unknown", "unknown_tool", "", &client, 1),
            signal(UpdateProfileAction::ID, "invalid_arguments", "", &client, 1),
        ]
    );
    let stored = sqlx::query_scalar!(r#"SELECT to_jsonb(c) AS "row!" FROM api_problem_counts c"#)
        .fetch_all(&db)
        .await
        .unwrap();
    assert!(
        stored
            .iter()
            .all(|row| !row.to_string().contains(MADE_UP_TOOL))
    );
}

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
    assert_eq!(
        counted(&db).await,
        [
            signal(
                UpdateProfileAction::ID,
                "internal_error",
                "",
                &api_client,
                1
            ),
            signal(
                UpdateProfileAction::ID,
                "internal_error",
                "",
                &mcp_client,
                1
            ),
        ]
    );
}

async fn both_answers(app: &Router, api: &str, mcp_token: &str) -> [(StatusCode, Value); 2] {
    let tool = call_tool(
        Some(mcp_token),
        "update_profile",
        json!({ "name": too_long() }),
    );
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
