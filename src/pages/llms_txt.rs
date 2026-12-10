use topcoat::{
    Result,
    context::Cx,
    router::{href, route},
};

use crate::account::tabs::AccountSection;
use crate::action::ActionProblem;
use crate::api::action::ApiAction;
use crate::api::catalog::TITLE;
use crate::api::problem::ApiFailure;
use crate::api::registry::endpoints;
use crate::api::tool::tool_name;
use crate::api::v1::docs::openapi_document;
use crate::billing::api::GetBillingAction;
use crate::entitlement::Feature;
use crate::feedback::api::SendFeedbackAction;
use crate::mcp::{LEGACY_VERSIONS, MODERN_VERSION, mcp_endpoint};
use crate::pages::ai_assistants::{HEADING as ASSISTANTS_HEADING, ai_assistants_page};
use crate::pages::api_docs::api_docs_page;
use crate::pages::skill_md::skill_md;
use crate::site::SITE_NAME;
use crate::web::app;

fn endpoint_lines() -> Vec<String> {
    endpoints()
        .iter()
        .map(|endpoint| {
            format!(
                "- `{} {}`: {} (scope `{}`)",
                endpoint.method.as_str(),
                endpoint.path,
                endpoint.summary,
                endpoint.scope_name()
            )
        })
        .collect()
}

#[route(GET "/llms.txt")]
pub async fn llms_txt(cx: &Cx) -> Result<String> {
    let links = reference_links(cx);
    let mcp = app(cx).url(&href!(mcp_endpoint).resolve(cx));
    let endpoints = endpoint_lines();
    let feedback_method = SendFeedbackAction::METHOD.as_str();
    let feedback_path = SendFeedbackAction::PATH;
    let feedback_name = tool_name(SendFeedbackAction::ID);
    let mcp_and_plans = mcp_and_plans(&mcp);

    Ok(format!(
        "# {SITE_NAME}\n\n\
         > {TITLE}: a JSON API for acting on a user's account with a personal API token.\n\n\
         {links}\
         ## Using the API\n\n\
         Send `Authorization: Bearer <token>`. Errors are `application/problem+json` with a \
         stable `code`, a `detail` that says how to fix the request and, for field problems, \
         `errors[].field`. A missing scope is a 403 `insufficient_scope` naming the scope.\n\n\
         ## Endpoints\n\n{}\n\n\
         {mcp_and_plans}\
         ## Feedback\n\n\
         If an endpoint, its schema, an error or these docs got in your way, tell us: \
         `{feedback_method} {feedback_path}` (MCP tool `{feedback_name}`) works with any token, whatever its \
         scopes. Say what you tried, what you expected and what happened; include the endpoint, \
         the error `code` and the `x-request-id` header (`request_id` in an MCP error) if you have them. \
         Never include secrets.\n",
        endpoints.join("\n")
    ))
}

fn reference_links(cx: &Cx) -> String {
    let openapi = app(cx).url(&href!(openapi_document).resolve(cx));
    let docs = app(cx).url(&href!(api_docs_page).resolve(cx));
    let tokens = app(cx).url(&AccountSection::ApiTokens.path());
    let assistants = app(cx).url(&href!(ai_assistants_page).resolve(cx));
    let skill = app(cx).url(&href!(skill_md).resolve(cx));
    format!(
        "- [OpenAPI document]({openapi}): every endpoint, schema, scope and error code\n\
         - [API reference]({docs}): the same, for people\n\
         - [Create a token]({tokens}): tokens are created by the account owner in the app\n\
         - [{ASSISTANTS_HEADING}]({assistants}): connect Claude, ChatGPT, coding agents and other \
         MCP clients by signing in\n\
         - [SKILL.md]({skill}): instructions an agent reads to set itself up\n\n"
    )
}

fn mcp_and_plans(mcp: &str) -> String {
    let upgrade = ApiFailure::UpgradeRequired.code();
    let billing_path = GetBillingAction::PATH;
    let billing_tool = GetBillingAction::ID.replace('-', "_");
    let features: Vec<String> = Feature::ALL
        .iter()
        .map(|feature| format!("`{}`", feature.key()))
        .collect();
    let legacy = LEGACY_VERSIONS
        .map(|version| format!("`{version}`"))
        .join(", ");
    format!(
        "## MCP\n\n\
         The same actions are MCP tools at `{mcp}` (Streamable HTTP, JSON-RPC 2.0, \
         protocol `{MODERN_VERSION}` without `initialize`, or {legacy} after `initialize`). \
         Create a token with \"Used by: AI assistants (MCP)\" \
         and send it as a Bearer token; `tools/list` shows only the tools the token's scopes allow. \
         An app connected by signing in needs an account whose plan includes connected apps: \
         otherwise its tool calls return `isError` with code `{upgrade}` until the account \
         upgrades, and public tools keep working.\n\n\
         ## Plans and features\n\n\
         `GET {billing_path}` (MCP tool `{billing_tool}`) returns the account's plan and `features`, \
         the features it has as keys ({}; `[]` on Free).\n\n",
        features.join(", ")
    )
}
