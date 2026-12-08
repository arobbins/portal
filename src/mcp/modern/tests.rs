use serde_json::{Value, json};
use topcoat::router::StatusCode;

use crate::api::browser_task::browser_tasks;
use crate::mcp::handle;
use crate::mcp::rpc::McpResponse;
use crate::mcp::version::{MODERN_VERSION, McpHeaders};

fn app() -> crate::env::App {
    let db = sqlx::postgres::PgPoolOptions::new()
        .acquire_timeout(std::time::Duration::from_secs(2))
        .connect_lazy("postgres://127.0.0.1:1/unused")
        .unwrap();
    crate::env::App::for_tests(db)
}

fn headers(version: &str, method: &str, name: Option<&str>) -> McpHeaders {
    McpHeaders {
        protocol_version: Some(version.to_string()),
        method: Some(method.to_string()),
        name: name.map(str::to_string),
    }
}

fn request(method: &str, version: &str, params: Value) -> Value {
    let mut params = params;
    params["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion": version,
        "io.modelcontextprotocol/clientInfo": { "name": "test", "version": "1" },
        "io.modelcontextprotocol/clientCapabilities": {},
    });
    json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params })
}

async fn send(headers: McpHeaders, message: Value) -> (StatusCode, Value) {
    let app = app();
    let env = app.env(None);
    let response: McpResponse = handle(&env, None, &headers, message).await;
    (
        response.0,
        serde_json::from_str(&response.2).unwrap_or(Value::Null),
    )
}

async fn modern(method: &str, name: Option<&str>, params: Value) -> (StatusCode, Value) {
    send(
        headers(MODERN_VERSION, method, name),
        request(method, MODERN_VERSION, params),
    )
    .await
}

#[tokio::test]
async fn discovery_and_the_tool_list_are_complete_cacheable_results() {
    let (status, discover) = modern("server/discover", None, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    let result = &discover["result"];
    assert_eq!(result["resultType"], "complete");
    assert_eq!(result["cacheScope"], "public");
    assert_eq!(result["ttlMs"], 3_600_000);
    assert_eq!(
        result["supportedVersions"],
        json!(["2026-07-28", "2025-11-25", "2025-06-18", "2025-03-26"])
    );
    assert!(result["capabilities"]["tools"].is_object());
    assert_eq!(
        result["_meta"]["io.modelcontextprotocol/serverInfo"]["name"],
        crate::site::SITE_NAME
    );

    let (status, list) = modern("tools/list", None, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    let result = &list["result"];
    assert_eq!(result["resultType"], "complete");
    assert_eq!(result["cacheScope"], "private");
    assert_eq!(result["ttlMs"], 300_000);
    let names: Vec<&str> = result["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, vec!["list_plans"]);
}

#[tokio::test]
async fn a_tool_that_needs_an_account_asks_for_sign_in() {
    let params = json!({ "name": "get_profile", "arguments": {} });

    let (status, _) = modern("tools/call", Some("get_profile"), params).await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn headers_that_dont_match_the_body_are_refused_first() {
    let call = json!({ "name": "get_profile" });
    let mismatched = [
        (
            headers(MODERN_VERSION, "tools/list", None),
            request("server/discover", MODERN_VERSION, json!({})),
        ),
        (
            McpHeaders {
                method: None,
                ..headers(MODERN_VERSION, "", None)
            },
            request("tools/list", MODERN_VERSION, json!({})),
        ),
        (
            headers(MODERN_VERSION, "tools/call", None),
            request("tools/call", MODERN_VERSION, call.clone()),
        ),
        (
            headers(MODERN_VERSION, "tools/call", Some("list_plans")),
            request("tools/call", MODERN_VERSION, call.clone()),
        ),
        (
            headers(MODERN_VERSION, "tools/call", Some("=?base64?not base64?=")),
            request("tools/call", MODERN_VERSION, call.clone()),
        ),
        (
            headers(MODERN_VERSION, "tools/list", None),
            request("tools/list", "2025-11-25", json!({})),
        ),
        (
            headers("2030-01-01", "tools/list", None),
            request("tools/list", MODERN_VERSION, json!({})),
        ),
    ];

    for (headers, message) in mismatched {
        let (status, body) = send(headers.clone(), message).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{headers:?}");
        assert_eq!(body["error"]["code"], -32020, "{headers:?}");
        assert_eq!(body["id"], 1);
    }
}

#[tokio::test]
async fn a_request_without_the_required_meta_is_invalid() {
    let mut without_capabilities = request("tools/list", MODERN_VERSION, json!({}));
    without_capabilities["params"]["_meta"]
        .as_object_mut()
        .unwrap()
        .remove("io.modelcontextprotocol/clientCapabilities");
    let mut capabilities_not_an_object = request("tools/list", MODERN_VERSION, json!({}));
    capabilities_not_an_object["params"]["_meta"]["io.modelcontextprotocol/clientCapabilities"] =
        json!("none");
    let mut without_version = request("tools/list", MODERN_VERSION, json!({}));
    without_version["params"]["_meta"]
        .as_object_mut()
        .unwrap()
        .remove("io.modelcontextprotocol/protocolVersion");
    let without_meta = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });

    for message in [
        without_meta,
        without_version,
        without_capabilities,
        capabilities_not_an_object,
    ] {
        let (status, body) = send(headers(MODERN_VERSION, "tools/list", None), message).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["error"]["code"], -32602, "{body}");
    }
}

#[tokio::test]
async fn missing_meta_is_checked_after_the_method_and_before_the_version() {
    let mut message = request("tools/list", "2025-11-25", json!({}));
    message["params"]["_meta"]
        .as_object_mut()
        .unwrap()
        .remove("io.modelcontextprotocol/clientCapabilities");

    let (_, wrong_method) = send(
        headers(MODERN_VERSION, "server/discover", None),
        message.clone(),
    )
    .await;
    let (_, wrong_version) =
        send(headers(MODERN_VERSION, "tools/list", None), message.clone()).await;
    let (_, unsupported) = send(headers("2030-01-01", "tools/list", None), message).await;

    assert_eq!(wrong_method["error"]["code"], -32020);
    assert_eq!(wrong_version["error"]["code"], -32602);
    assert_eq!(unsupported["error"]["code"], -32602);
}

#[tokio::test]
async fn an_encoded_tool_name_is_decoded_before_it_is_compared() {
    let encoded = "=?base64?bGlzdF9wbGFucw==?=";
    let params = json!({ "name": "list_plans", "arguments": {} });

    let (status, body) = modern("tools/call", Some(encoded), params).await;

    assert_ne!(body["error"]["code"], -32020, "{body}");
    assert_ne!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn an_unsupported_version_lists_the_supported_ones() {
    let (status, body) = send(
        headers("2030-01-01", "tools/list", None),
        request("tools/list", "2030-01-01", json!({})),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], -32022);
    assert_eq!(body["error"]["data"]["requested"], "2030-01-01");
    let supported = body["error"]["data"]["supported"].as_array().unwrap();
    assert!(supported.contains(&json!("2026-07-28")));
    assert!(supported.contains(&json!("2025-11-25")));
}

#[tokio::test]
async fn methods_this_era_doesnt_have_are_not_found() {
    for method in ["ping", "initialize", "resources/list", "nope"] {
        let (status, body) = modern(method, None, json!({})).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method}");
        assert_eq!(body["error"]["code"], -32601, "{method}");
    }
}

#[tokio::test]
async fn discovery_instructions_link_what_only_the_person_can_do_in_their_browser() {
    let (_, discover) = modern("server/discover", None, json!({})).await;

    let instructions = discover["result"]["instructions"].as_str().unwrap();
    for task in browser_tasks() {
        let line = format!("- {}: {}", task.what, app().url(&task.path));
        assert!(instructions.contains(&line), "{line}");
    }
}
