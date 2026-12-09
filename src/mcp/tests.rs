use std::sync::Arc;

use super::*;
use crate::api::browser_task::browser_tasks;
use crate::api::scope::ApiScope;
use crate::ids::ApiTokenId;
use crate::user::model::User;

fn caller(scopes: Vec<ApiScope>) -> Caller {
    Caller::api_token(
        Arc::new(User::default_for_tests()),
        ApiTokenId::new(1),
        scopes,
    )
}

fn body(response: &McpResponse) -> Value {
    serde_json::from_str(&response.2).unwrap()
}

fn legacy() -> McpHeaders {
    McpHeaders::default()
}

#[tokio::test]
async fn requests_are_validated_and_notifications_get_no_reply() {
    let db = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy("postgres://localhost/unused")
        .unwrap();
    let app = crate::env::App::for_tests(db);
    let env = app.env(None);
    let reader = caller(vec![ApiScope::ProfileRead]);

    let notification = handle(
        &env,
        Some(&reader),
        &legacy(),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
    )
    .await;
    assert_eq!(notification.0, StatusCode::ACCEPTED);

    let unknown = handle(
        &env,
        Some(&reader),
        &legacy(),
        json!({ "jsonrpc": "2.0", "id": 1, "method": "nope" }),
    )
    .await;
    assert_eq!(unknown.0, StatusCode::OK);
    assert_eq!(
        body(&unknown)["error"]["code"],
        RpcError::MethodNotFound.code()
    );

    let not_rpc = handle(&env, Some(&reader), &legacy(), json!({ "id": 2 })).await;
    assert_eq!(not_rpc.0, StatusCode::BAD_REQUEST);

    let call = handle(
        &env,
        Some(&reader),
        &legacy(),
        json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "get_profile" } }),
    )
    .await;
    assert_eq!(
        body(&call)["result"]["structuredContent"]["email"],
        "tester@example.test"
    );
    assert!(body(&call)["result"].get("resultType").is_none());
}

fn app_without_a_database() -> crate::env::App {
    let db = sqlx::postgres::PgPoolOptions::new()
        .acquire_timeout(std::time::Duration::from_secs(2))
        .connect_lazy("postgres://127.0.0.1:1/unused")
        .unwrap();
    crate::env::App::for_tests(db)
}

#[tokio::test]
async fn a_server_error_in_a_tool_is_a_json_rpc_internal_error() {
    let app = app_without_a_database();
    let env = app.env(None);
    let reader = caller(vec![ApiScope::ProfileRead]);

    let call = handle(
        &env,
        Some(&reader),
        &legacy(),
        json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": "get_newsletters" } }),
    )
    .await;

    assert_eq!(call.0, StatusCode::INTERNAL_SERVER_ERROR);
    let reply = body(&call);
    assert_eq!(reply["id"], 7);
    assert_eq!(reply["error"]["code"], RpcError::Internal.code());
    assert_eq!(RpcError::Internal.code(), -32603);
    assert!(
        !reply["error"]["message"]
            .as_str()
            .unwrap()
            .contains("127.0.0.1")
    );
}

#[tokio::test]
async fn any_object_without_an_id_is_a_notification() {
    let app = app_without_a_database();
    let env = app.env(None);

    for message in [
        json!({}),
        json!({ "method": "notifications/initialized" }),
        json!({ "jsonrpc": "1.0", "method": 5 }),
    ] {
        let reply = handle(&env, None, &legacy(), message.clone()).await;
        assert_eq!(reply.0, StatusCode::ACCEPTED, "{message}");
        assert!(reply.2.is_empty(), "{message}");
    }
}

#[tokio::test]
async fn a_legacy_version_header_is_served_as_before() {
    let app = app_without_a_database();
    let env = app.env(None);
    let headers = McpHeaders {
        protocol_version: Some("2025-06-18".to_string()),
        ..McpHeaders::default()
    };

    let ping = handle(
        &env,
        None,
        &headers,
        json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" }),
    )
    .await;

    assert_eq!(ping.0, StatusCode::OK);
    assert_eq!(body(&ping)["result"], json!({}));
}

#[tokio::test]
async fn the_instructions_link_what_only_the_person_can_do_in_their_browser() {
    let app = app_without_a_database();
    let env = app.env(None);

    let answer = handle(
        &env,
        None,
        &legacy(),
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }),
    )
    .await;

    let instructions = body(&answer)["result"]["instructions"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(instructions.contains("in their browser"));
    assert!(!browser_tasks().is_empty());
    for task in browser_tasks() {
        let line = format!("- {}: {}", task.what, app.url(&task.path));
        assert!(instructions.contains(&line), "{line}");
    }
}

#[tokio::test]
async fn the_instructions_say_to_send_feedback_with_the_code_and_request_id() {
    let app = app_without_a_database();

    let text = instructions(&app.env(None));

    let feedback = format!("call `{}`", tool_name(FEEDBACK_TOOL_ID));
    assert!(text.contains(&feedback), "{text}");
    assert!(text.contains("with that `code` and `request_id`"), "{text}");
}
