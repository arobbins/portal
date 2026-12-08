use serde_json::{Value, json};

use super::rpc::{Answer, RpcError};
use super::tools::{call_tool, list_tools};
use super::version::LEGACY_VERSIONS;
use super::{Request, instructions, server_info};
use crate::action::Caller;
use crate::env::Env;

pub(super) async fn answer(
    env: &Env<'_>,
    caller: Option<&Caller>,
    request: &Request,
) -> topcoat::Result<Answer> {
    Ok(match request.method.as_str() {
        "initialize" => Answer::Result(initialize(&request.params)),
        "ping" => Answer::Result(json!({})),
        "tools/list" => Answer::Result(list_tools(caller)),
        "tools/call" => call_tool(env, caller, &request.params).await?,
        other => Answer::Error(
            RpcError::MethodNotFound,
            format!(
                "Unknown method `{other}`. After initialize this server supports ping, tools/list and tools/call."
            ),
        ),
    })
}

pub(super) fn initialize(params: &Value) -> Value {
    let latest = LEGACY_VERSIONS[0];
    let requested = params["protocolVersion"].as_str().unwrap_or(latest);
    let version = if LEGACY_VERSIONS.contains(&requested) {
        requested
    } else {
        latest
    };

    json!({
        "protocolVersion": version,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": server_info(),
        "instructions": instructions(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initialize_agrees_on_a_supported_version_and_offers_the_latest_otherwise() {
        let agreed = |requested: Value| initialize(&json!({ "protocolVersion": requested }));

        for version in LEGACY_VERSIONS {
            assert_eq!(agreed(json!(version))["protocolVersion"], version);
        }
        assert_eq!(agreed(json!("2030-01-01"))["protocolVersion"], "2025-11-25");
        assert_eq!(agreed(json!("2026-07-28"))["protocolVersion"], "2025-11-25");
        assert_eq!(agreed(Value::Null)["protocolVersion"], "2025-11-25");
    }
}
