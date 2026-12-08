use serde_json::{Value, json};
use topcoat::Result;

use super::rpc::{Answer, RpcError};
use super::schema::self_contained;
use crate::action::{Caller, Denied};
use crate::api::action::Effect;
use crate::api::registry::tools;
use crate::api::tool::{Tool, ToolOutcome};
use crate::env::Env;

fn usable(caller: Option<&Caller>, tool: &Tool) -> bool {
    match caller {
        Some(caller) => matches!(
            caller.require(tool.permission),
            Ok(()) | Err(Denied::UpgradeRequired(_))
        ),
        None => tool.run_public.is_some(),
    }
}

fn annotations(effect: Effect) -> Value {
    json!({
        "readOnlyHint": effect.read_only(),
        "destructiveHint": false,
        "idempotentHint": effect.idempotent(),
        "openWorldHint": false,
    })
}

pub(super) fn describe(tool: &Tool) -> Value {
    let endpoint = &tool.endpoint;
    let input = endpoint
        .request
        .as_ref()
        .map(self_contained)
        .unwrap_or_else(
            || json!({ "type": "object", "properties": {}, "additionalProperties": false }),
        );

    json!({
        "name": tool.name(),
        "title": endpoint.summary,
        "description": format!("{} {}", endpoint.description, endpoint.access_note()),
        "inputSchema": input,
        "outputSchema": self_contained(&endpoint.response),
        "annotations": annotations(tool.effect),
    })
}

pub(super) fn list_tools(caller: Option<&Caller>) -> Value {
    let tools: Vec<Value> = tools()
        .iter()
        .filter(|tool| usable(caller, tool))
        .map(describe)
        .collect();

    json!({ "tools": tools })
}

pub(super) async fn call_tool(
    env: &Env<'_>,
    caller: Option<&Caller>,
    params: &Value,
) -> Result<Answer> {
    let Some(name) = params["name"].as_str() else {
        return Ok(Answer::Error(
            RpcError::InvalidParams,
            "tools/call needs a \"name\".".to_string(),
        ));
    };
    let all = tools();
    let Some(tool) = all.iter().find(|tool| tool.name() == name) else {
        return Ok(Answer::Error(
            RpcError::InvalidParams,
            format!("Unknown tool `{name}`. Call tools/list to see what this token can use."),
        ));
    };
    let arguments = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));

    let outcome = match (caller, tool.run_public) {
        (Some(caller), _) => (tool.run)(env, caller, arguments).await?,
        (None, Some(run_public)) => run_public(env, arguments).await?,
        (None, None) => return Ok(Answer::SignIn),
    };
    Ok(tool_answer(outcome))
}

pub(super) fn tool_answer(outcome: ToolOutcome) -> Answer {
    match outcome {
        ToolOutcome::Success(output) => Answer::Result(json!({
            "content": [{ "type": "text", "text": pretty(&output) }],
            "structuredContent": output,
            "isError": false,
        })),
        ToolOutcome::Failed(problem) => Answer::Result(json!({
            "content": [{ "type": "text", "text": pretty(&problem) }],
            "isError": true,
        })),
        ToolOutcome::InvalidArguments(reason) => Answer::Error(
            RpcError::InvalidParams,
            format!("The arguments don't match the tool's inputSchema: {reason}"),
        ),
    }
}

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default()
}

#[cfg(test)]
mod tests;
