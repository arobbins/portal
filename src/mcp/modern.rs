use base64::Engine;
use serde_json::{Value, json};
use topcoat::router::StatusCode;

use super::rpc::{Answer, McpResponse, RpcError, rpc_error, rpc_error_with_data};
use super::tools::{call_tool, list_tools};
use super::version::{MODERN_VERSION, McpHeaders, PROTOCOL_VERSION_META, supported_versions};
use super::{Request, instructions, server_info};
use crate::action::Caller;
use crate::env::Env;

const SERVER_INFO_META: &str = "io.modelcontextprotocol/serverInfo";
const CLIENT_CAPABILITIES_META: &str = "io.modelcontextprotocol/clientCapabilities";
const DISCOVERY_TTL_MS: u64 = 3_600_000;
const TOOL_LIST_TTL_MS: u64 = 300_000;
const ENCODED_PREFIX: &str = "=?base64?";
const ENCODED_SUFFIX: &str = "?=";

#[derive(Debug)]
pub(super) enum Refusal {
    HeaderMismatch(String),
    MissingMeta(String),
    UnsupportedVersion(String),
    UnknownMethod(String),
}

#[derive(Clone, Copy)]
enum CacheScope {
    Public,
    Private,
}

pub(super) fn check(headers: &McpHeaders, version: &str, request: &Request) -> Result<(), Refusal> {
    check_headers(headers, request).map_err(Refusal::HeaderMismatch)?;
    let sent = required_meta(request).map_err(Refusal::MissingMeta)?;
    if sent != version {
        return Err(Refusal::HeaderMismatch(format!(
            "Header mismatch: the MCP-Protocol-Version header must equal params._meta[\"{PROTOCOL_VERSION_META}\"]."
        )));
    }
    if version != MODERN_VERSION {
        return Err(Refusal::UnsupportedVersion(version.to_string()));
    }
    match request.method.as_str() {
        "server/discover" | "tools/list" | "tools/call" => Ok(()),
        other => Err(Refusal::UnknownMethod(other.to_string())),
    }
}

fn required_meta(request: &Request) -> Result<&str, String> {
    let meta = &request.params["_meta"];
    let Some(version) = meta[PROTOCOL_VERSION_META].as_str() else {
        return Err(format!(
            "Send params._meta[\"{PROTOCOL_VERSION_META}\"] with the protocol version."
        ));
    };
    if !meta[CLIENT_CAPABILITIES_META].is_object() {
        return Err(format!(
            "Send params._meta[\"{CLIENT_CAPABILITIES_META}\"] as an object ({{}} when the client has none)."
        ));
    }
    Ok(version)
}

fn check_headers(headers: &McpHeaders, request: &Request) -> Result<(), String> {
    let method = request.method.as_str();
    if headers.method.as_deref() != Some(method) {
        return Err(format!(
            "Header mismatch: send the Mcp-Method header with the request's method, `{method}`."
        ));
    }
    if let Some(field) = name_field(method) {
        let header = headers.name.as_deref().map(decoded);
        if header.as_ref().map(Option::as_deref) != request.params[field].as_str().map(Some) {
            return Err(format!(
                "Header mismatch: send the Mcp-Name header with the request's params.{field}."
            ));
        }
    }
    Ok(())
}

fn name_field(method: &str) -> Option<&'static str> {
    match method {
        "tools/call" | "prompts/get" => Some("name"),
        "resources/read" => Some("uri"),
        _ => None,
    }
}

fn decoded(header: &str) -> Option<String> {
    let Some(encoded) = header
        .strip_prefix(ENCODED_PREFIX)
        .and_then(|rest| rest.strip_suffix(ENCODED_SUFFIX))
    else {
        return Some(header.to_string());
    };
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .ok()?;
    String::from_utf8(bytes).ok()
}

pub(super) async fn answer(
    env: &Env<'_>,
    caller: Option<&Caller>,
    request: &Request,
) -> topcoat::Result<Answer> {
    let answer = match request.method.as_str() {
        "server/discover" => Answer::Result(cacheable(discover(env), CacheScope::Public)),
        "tools/list" => Answer::Result(cacheable(list_tools(caller), CacheScope::Private)),
        _ => call_tool(env, caller, &request.params).await?,
    };
    Ok(match answer {
        Answer::Result(result) => Answer::Result(complete(result)),
        other => other,
    })
}

fn discover(env: &Env<'_>) -> Value {
    json!({
        "supportedVersions": supported_versions(),
        "capabilities": { "tools": {} },
        "instructions": instructions(env),
    })
}

fn cacheable(mut result: Value, scope: CacheScope) -> Value {
    let (scope, ttl) = match scope {
        CacheScope::Public => ("public", DISCOVERY_TTL_MS),
        CacheScope::Private => ("private", TOOL_LIST_TTL_MS),
    };
    result["cacheScope"] = json!(scope);
    result["ttlMs"] = json!(ttl);
    result
}

fn complete(mut result: Value) -> Value {
    result["resultType"] = json!("complete");
    result["_meta"] = json!({ SERVER_INFO_META: server_info() });
    result
}

pub(super) fn refuse(id: Value, refusal: Refusal) -> McpResponse {
    match refusal {
        Refusal::HeaderMismatch(message) => rpc_error(id, RpcError::HeaderMismatch, &message),
        Refusal::MissingMeta(message) => {
            let (_, headers, body) = rpc_error(id, RpcError::InvalidParams, &message);
            (StatusCode::BAD_REQUEST, headers, body)
        }
        Refusal::UnsupportedVersion(requested) => rpc_error_with_data(
            id,
            RpcError::UnsupportedProtocolVersion,
            "Unsupported protocol version",
            json!({ "supported": supported_versions(), "requested": requested }),
        ),
        Refusal::UnknownMethod(method) => {
            let message = format!(
                "Unknown method `{method}`. With protocol {MODERN_VERSION} this server supports server/discover, tools/list and tools/call."
            );
            let (_, headers, body) = rpc_error(id, RpcError::MethodNotFound, &message);
            (StatusCode::NOT_FOUND, headers, body)
        }
    }
}

#[cfg(test)]
mod tests;
