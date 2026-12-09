use axum::http::{
    HeaderValue,
    header::{ORIGIN, WWW_AUTHENTICATE},
};
use serde_json::{Value, json};
use topcoat::{
    Result,
    context::Cx,
    router::{Body, BodyLimit, StatusCode, request, route},
};

use crate::action::Caller;
use crate::api::auth::{ApiAuthProblem, authenticate};
use crate::api::body::{MAX_JSON_BODY, read_json};
use crate::api::browser_task::in_the_browser;
use crate::api::problem::{no_store, or_internal_error};
use crate::api::registry::FEEDBACK_TOOL_ID;
use crate::api::scope::TokenAudience;
use crate::api::tool::tool_name;
use crate::env::Env;
use crate::routes::PROTECTED_RESOURCE_METADATA_PATH;
use crate::site::SITE_NAME;
use crate::web::{config, env};
use rpc::{Answer, McpResponse, RpcError, from_api, internal_error, rpc_error, rpc_result};
use url::Url;
use version::McpHeaders;
pub use version::{LEGACY_VERSIONS, MODERN_VERSION};

mod legacy;
mod modern;
mod rpc;
mod schema;
mod tools;
mod version;

#[route(POST "/mcp", with(BodyLimit::max(MAX_JSON_BODY)))]
pub async fn mcp_endpoint(cx: &Cx, body: Body) -> Result<McpResponse> {
    if from_another_site(cx) {
        let message = "Pages on other sites can't call this server.";
        let (_, headers, body) = rpc_error(Value::Null, RpcError::InvalidRequest, message);
        return Ok((StatusCode::FORBIDDEN, headers, body));
    }
    let env = env(cx);
    let headers = McpHeaders::read(request::headers(cx));
    let caller = match authenticate(cx, TokenAudience::Mcp).await {
        Ok(Ok(caller)) => Some(caller),
        Ok(Err(ApiAuthProblem::MissingToken)) => None,
        Ok(Err(problem)) => return Ok(unauthorized(&env, problem)),
        Err(error) => return Ok(from_api(or_internal_error(Err(error)))),
    };
    let message: Value = match read_json(cx, body).await {
        Ok(Ok(message)) => message,
        Ok(Err(response)) => return Ok(from_api(response)),
        Err(error) => return Ok(internal_error(Value::Null, &error, env.request_id)),
    };

    Ok(handle(&env, caller.as_ref(), &headers, message).await)
}

fn from_another_site(cx: &Cx) -> bool {
    let Some(origin) = request::headers(cx).get(ORIGIN) else {
        return false;
    };
    let sent = origin
        .to_str()
        .ok()
        .and_then(|origin| Url::parse(origin).ok())
        .map(|url| url.origin().ascii_serialization());
    sent.as_deref() != Some(config(cx).origin())
}

fn unauthorized(env: &Env<'_>, problem: ApiAuthProblem) -> McpResponse {
    let (status, mut headers, body) = from_api(problem.response());
    let metadata = env.app.url(PROTECTED_RESOURCE_METADATA_PATH);
    let challenge = match problem {
        ApiAuthProblem::InvalidToken => {
            format!("Bearer resource_metadata=\"{metadata}\", error=\"invalid_token\"")
        }
        _ => format!("Bearer resource_metadata=\"{metadata}\""),
    };
    if let Ok(value) = HeaderValue::from_str(&challenge) {
        headers.insert(WWW_AUTHENTICATE, value);
    }
    (status, headers, body)
}

struct Request {
    id: Value,
    method: String,
    params: Value,
}

fn parse(message: &Value) -> std::result::Result<Request, Box<McpResponse>> {
    let Some(request) = message.as_object() else {
        return Err(Box::new(rpc_error(
            Value::Null,
            RpcError::InvalidRequest,
            "Send one JSON-RPC 2.0 object.",
        )));
    };
    let Some(id) = request.get("id").cloned() else {
        return Err(Box::new((StatusCode::ACCEPTED, no_store(), String::new())));
    };
    let method = request.get("method").and_then(Value::as_str);
    let (Some("2.0"), Some(method)) = (request.get("jsonrpc").and_then(Value::as_str), method)
    else {
        return Err(Box::new(rpc_error(
            id,
            RpcError::InvalidRequest,
            "A request needs \"jsonrpc\": \"2.0\" and a \"method\".",
        )));
    };
    Ok(Request {
        id,
        method: method.to_string(),
        params: request.get("params").cloned().unwrap_or_else(|| json!({})),
    })
}

async fn handle(
    env: &Env<'_>,
    caller: Option<&Caller>,
    headers: &McpHeaders,
    message: Value,
) -> McpResponse {
    let request = match parse(&message) {
        Ok(request) => request,
        Err(response) => return *response,
    };
    let answer = match headers.modern_version() {
        Some(version) => match modern::check(headers, version, &request) {
            Ok(()) => modern::answer(env, caller, &request).await,
            Err(refusal) => return modern::refuse(request.id, refusal),
        },
        None => legacy::answer(env, caller, &request).await,
    };
    match answer {
        Ok(Answer::Result(result)) => rpc_result(request.id, result),
        Ok(Answer::Error(error, message)) => rpc_error(request.id, error, &message),
        Ok(Answer::SignIn) => unauthorized(env, ApiAuthProblem::MissingToken),
        Err(error) => internal_error(request.id, &error, env.request_id),
    }
}

fn server_info() -> Value {
    json!({ "name": SITE_NAME, "version": env!("CARGO_PKG_VERSION") })
}

fn instructions(env: &Env<'_>) -> String {
    format!(
        "Tools act on the account that owns the token, within the token's scopes. Errors come back as problem JSON with a stable `code`, a `detail` that says how to fix the call and the call's `request_id`. If a tool, its schema or an error got in your way, call `{}` to tell the people who run this API, with that `code` and `request_id`; they use it to fix the API and its docs.\n\n{}",
        tool_name(FEEDBACK_TOOL_ID),
        in_the_browser(|path| env.app.url(path))
    )
}

#[cfg(test)]
mod tests;
