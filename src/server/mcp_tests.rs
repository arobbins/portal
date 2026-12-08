use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;

use super::oauth_tests::send;
use super::tests::test_app_with;

const MODERN: &str = "2026-07-28";

fn post(body: &Value, headers: &[(&str, &str)]) -> Request<Body> {
    let mut request = Request::post("/mcp")
        .header("host", "localhost")
        .header("content-type", "application/json");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    request.body(Body::from(body.to_string())).unwrap()
}

fn modern(method: &str, params: Value) -> Value {
    let mut params = params;
    params["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion": MODERN,
        "io.modelcontextprotocol/clientCapabilities": {},
    });
    json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params })
}

#[sqlx::test]
async fn requests_from_another_site_are_refused(db: PgPool) {
    let app = test_app_with(db);
    let ping = json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" });

    let rebinding = Request::post("/mcp")
        .header("host", "elsewhere.test")
        .header("origin", "http://elsewhere.test")
        .header("content-type", "application/json")
        .body(Body::from(ping.to_string()))
        .unwrap();
    let (status, _, _) = send(&app, rebinding).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    for (origin, expected) in [
        (Some("https://elsewhere.test"), StatusCode::FORBIDDEN),
        (Some("null"), StatusCode::FORBIDDEN),
        (Some("http://localhost"), StatusCode::OK),
        (None, StatusCode::OK),
    ] {
        let headers: Vec<(&str, &str)> = origin
            .map(|origin| ("origin", origin))
            .into_iter()
            .collect();
        let (status, _, _) = send(&app, post(&ping, &headers)).await;
        assert_eq!(status, expected, "{origin:?}");
    }
}

#[sqlx::test]
async fn a_modern_client_works_without_initialize(db: PgPool) {
    let app = test_app_with(db);
    let headers = |method| vec![("mcp-protocol-version", MODERN), ("mcp-method", method)];

    let discover = modern("server/discover", json!({}));
    let (status, _, body) = send(&app, post(&discover, &headers("server/discover"))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["result"]["resultType"], "complete");

    let call = modern("tools/call", json!({ "name": "get_profile" }));
    let mut call_headers = headers("tools/call");
    call_headers.push(("mcp-name", "get_profile"));
    let (status, response_headers, _) = send(&app, post(&call, &call_headers)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let challenge = response_headers["www-authenticate"].to_str().unwrap();
    assert!(challenge.contains(
        "resource_metadata=\"http://localhost/.well-known/oauth-protected-resource/mcp\""
    ));

    let wrong = modern("tools/list", json!({}));
    let (status, _, body) = send(&app, post(&wrong, &headers("server/discover"))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], -32020);

    let mut incapable = modern("tools/list", json!({}));
    incapable["params"]["_meta"]["io.modelcontextprotocol/clientCapabilities"] = Value::Null;
    let (status, _, body) = send(&app, post(&incapable, &headers("tools/list"))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], -32602);
}

#[sqlx::test]
async fn sessions_and_streams_are_never_offered(db: PgPool) {
    let app = test_app_with(db);
    let init = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} });

    let (_, headers, body) = send(&app, post(&init, &[("mcp-session-id", "abc")])).await;
    assert_eq!(body["result"]["protocolVersion"], "2025-11-25");
    assert!(!headers.contains_key("mcp-session-id"));

    let get = Request::get("/mcp")
        .header("host", "localhost")
        .header("accept", "text/event-stream")
        .body(Body::empty())
        .unwrap();
    let (status, _, _) = send(&app, get).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
}
