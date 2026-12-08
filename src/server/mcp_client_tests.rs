use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header::LOCATION};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::PgPool;

use super::oauth_tests::send;
use super::tests::test_app_with;
use crate::api::scope::ApiScope;
use crate::env::App;
use crate::oauth::authorize::live_request;
use crate::oauth::grant::challenge_of;
use crate::oauth::testing::{VERIFIER, approve_redirect, register_by_document};
use crate::user::model::User;
use crate::user::testing::active_user;

const PROFILES: [&str; 7] = [
    include_str!("../../docs/mcp-clients/claude.json"),
    include_str!("../../docs/mcp-clients/chatgpt.json"),
    include_str!("../../docs/mcp-clients/claude-code.json"),
    include_str!("../../docs/mcp-clients/codex.json"),
    include_str!("../../docs/mcp-clients/cursor.json"),
    include_str!("../../docs/mcp-clients/cursor-cloud.json"),
    include_str!("../../docs/mcp-clients/vscode.json"),
];
const MCP_URL: &str = "http://localhost/mcp";

#[derive(Debug, Deserialize)]
struct Profile {
    client: String,
    registration: Registration,
    redirect_uri: String,
    sends_resource: bool,
    scopes: String,
    adds_offline_access: bool,
    protocol_version: String,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Registration {
    Dynamic { request: Value },
    MetadataDocument { document: Value },
}

struct Replay<'a> {
    app: &'a App,
    router: &'a Router,
    profile: &'a Profile,
}

fn get(path: &str) -> Request<Body> {
    Request::get(path)
        .header("host", "localhost")
        .body(Body::empty())
        .unwrap()
}

fn form(path: &str, fields: &[(&str, &str)]) -> Request<Body> {
    Request::post(path)
        .header("host", "localhost")
        .header("content-type", "application/x-www-form-urlencoded")
        .body(Body::from(serde_urlencoded::to_string(fields).unwrap()))
        .unwrap()
}

fn rpc(token: &str, version: &str, method: &str, params: Value) -> Request<Body> {
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    let mut request = Request::post("/mcp")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("authorization", format!("Bearer {token}"));
    if method != "initialize" {
        request = request.header("mcp-protocol-version", version);
    }
    request.body(Body::from(body.to_string())).unwrap()
}

impl Replay<'_> {
    async fn register(&self) -> String {
        match &self.profile.registration {
            Registration::MetadataDocument { document } => {
                register_by_document(&self.app.env(None), document).await
            }
            Registration::Dynamic { request } => {
                let registration = Request::post("/oauth/register")
                    .header("host", "localhost")
                    .header("content-type", "application/json")
                    .body(Body::from(request.to_string()))
                    .unwrap();
                let (status, _, body) = send(self.router, registration).await;
                assert_eq!(
                    status,
                    StatusCode::CREATED,
                    "{}: {body}",
                    self.profile.client
                );
                body["client_id"].as_str().unwrap().to_string()
            }
        }
    }

    async fn scope(&self) -> String {
        assert_eq!(self.profile.scopes, "protected_resource_metadata");
        let resource = "/.well-known/oauth-protected-resource/mcp";
        let (_, _, resource) = send(self.router, get(resource)).await;
        let server = "/.well-known/oauth-authorization-server";
        let (_, _, server) = send(self.router, get(server)).await;
        let mut scopes: Vec<Value> = resource["scopes_supported"].as_array().unwrap().clone();
        let offline = json!("offline_access");
        if self.profile.adds_offline_access {
            assert!(
                server["scopes_supported"]
                    .as_array()
                    .unwrap()
                    .contains(&offline)
            );
            scopes.push(offline);
        }
        let names: Vec<&str> = scopes.iter().filter_map(Value::as_str).collect();
        names.join(" ")
    }

    fn resource(&self) -> Option<(&'static str, &'static str)> {
        self.profile.sends_resource.then_some(("resource", MCP_URL))
    }

    async fn start(&self, client_id: &str) -> String {
        let challenge = challenge_of(VERIFIER);
        let scope = self.scope().await;
        let mut query = vec![
            ("response_type", "code"),
            ("client_id", client_id),
            ("redirect_uri", self.profile.redirect_uri.as_str()),
            ("scope", scope.as_str()),
            ("state", "profile-state"),
            ("code_challenge", challenge.as_str()),
            ("code_challenge_method", "S256"),
        ];
        query.extend(self.resource());
        let path = format!(
            "/oauth/authorize?{}",
            serde_urlencoded::to_string(&query).unwrap()
        );
        let (status, headers, _) = send(self.router, get(&path)).await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{}", self.profile.client);
        let location = headers[LOCATION].to_str().unwrap();
        location.rsplit_once("request=").unwrap().1.to_string()
    }

    async fn authorize(&self, client_id: &str, user: &Arc<User>) -> String {
        let request = self.start(client_id).await;
        let request = request.as_str();
        let env = self.app.env(None);
        let scopes = live_request(&env, request).await.unwrap().unwrap().scopes;
        assert_eq!(
            scopes.len(),
            ApiScope::ALL
                .iter()
                .filter(|s| s.offered_by_sign_in())
                .count()
        );
        let redirect = approve_redirect(&env, user, request, &scopes).await;
        assert!(
            redirect.as_str().starts_with(&self.profile.redirect_uri),
            "{redirect}"
        );
        let code = redirect
            .query_pairs()
            .find(|(key, _)| key == "code")
            .unwrap()
            .1;
        code.into_owned()
    }

    async fn tokens(&self, client_id: &str, code: &str) -> String {
        let mut exchange = vec![
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", self.profile.redirect_uri.as_str()),
            ("client_id", client_id),
            ("code_verifier", VERIFIER),
        ];
        exchange.extend(self.resource());
        let (status, _, first) = send(self.router, form("/oauth/token", &exchange)).await;
        assert_eq!(status, StatusCode::OK, "{}: {first}", self.profile.client);
        let refresh_token = first["refresh_token"].as_str().unwrap();
        let mut refresh = vec![
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("client_id", client_id),
        ];
        refresh.extend(self.resource());
        let (status, _, second) = send(self.router, form("/oauth/token", &refresh)).await;
        assert_eq!(status, StatusCode::OK, "{}: {second}", self.profile.client);
        second["access_token"].as_str().unwrap().to_string()
    }

    async fn use_tools(&self, token: &str, email: &str) {
        let version = self.profile.protocol_version.as_str();
        let start = json!({ "protocolVersion": version, "capabilities": {}, "clientInfo": { "name": self.profile.client, "version": "1" } });
        let (_, _, initialized) = send(self.router, rpc(token, version, "initialize", start)).await;
        assert_eq!(
            initialized["result"]["protocolVersion"], version,
            "{}",
            self.profile.client
        );
        let (_, _, listed) = send(self.router, rpc(token, version, "tools/list", json!({}))).await;
        let tools = listed["result"]["tools"].as_array().unwrap();
        assert!(
            tools.iter().any(|tool| tool["name"] == "get_profile"),
            "{}",
            self.profile.client
        );
        let call = json!({ "name": "get_profile", "arguments": {} });
        let (status, _, called) = send(self.router, rpc(token, version, "tools/call", call)).await;
        assert_eq!(status, StatusCode::OK, "{}", self.profile.client);
        assert_eq!(called["result"]["structuredContent"]["email"], email);
    }
}

#[sqlx::test]
async fn every_recorded_client_connects_and_uses_a_tool(db: PgPool) {
    let app = App::for_tests(db.clone());
    let router = test_app_with(db.clone());

    for (index, text) in PROFILES.iter().enumerate() {
        let profile: Profile = serde_json::from_str(text).unwrap();
        let user = active_user(&format!("client-{index}@example.test"), &db).await;
        let replay = Replay {
            app: &app,
            router: &router,
            profile: &profile,
        };
        let client_id = replay.register().await;
        let code = replay.authorize(&client_id, &user).await;
        let token = replay.tokens(&client_id, &code).await;
        replay.use_tools(&token, &user.email).await;
    }
}
