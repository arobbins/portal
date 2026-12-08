use topcoat::{
    Result,
    context::Cx,
    router::{HeaderName, header, href, route},
};

use crate::api::action::Effect;
use crate::api::browser_task::in_the_browser;
use crate::api::registry::{FEEDBACK_TOOL_ID, tools};
use crate::api::tool::{Tool, tool_name};
use crate::mcp::mcp_endpoint;
use crate::routes::AI_ASSISTANTS_PATH;
use crate::site::SITE_NAME;
use crate::web::app;

type Markdown = ([(HeaderName, &'static str); 2], String);

pub const CACHED_FOR_AN_HOUR: &str = "public, max-age=3600";
pub const NEEDS_PRO: &str = "Connecting by signing in needs the Pro plan.";
pub const ASK_FIRST: &str = "Ask the person before using a tool that changes something or starts a payment. Tools that only read need no confirmation.";

pub fn mcp_address(cx: &Cx) -> String {
    app(cx).url(&href!(mcp_endpoint).resolve(cx))
}

fn what_it_does(effect: Effect) -> &'static str {
    if effect.read_only() {
        "reads"
    } else {
        "changes something"
    }
}

fn tool_line(tool: &Tool) -> String {
    format!(
        "- `{}`: {} ({})",
        tool.name(),
        tool.endpoint.summary,
        what_it_does(tool.effect)
    )
}

pub fn skill_text(address: &str, guide: &str, url: impl Fn(&str) -> String) -> String {
    let name = SITE_NAME.to_lowercase();
    let browser = in_the_browser(url);
    let tools: Vec<String> = tools().iter().map(tool_line).collect();
    let feedback = tool_name(FEEDBACK_TOOL_ID);
    format!(
        "---\n\
         name: {name}\n\
         description: {SITE_NAME}'s tools let an AI assistant use a person's {SITE_NAME} account for them, \
         within what they allow when they sign in. This file sets {SITE_NAME} up.\n\
         ---\n\n\
         # {SITE_NAME}\n\n\
         ## Connect\n\n\
         Add `{address}` as a remote MCP server (some assistants call it a connector or an app), \
         then let the person sign in to {SITE_NAME} in their browser and choose what you may do. \
         {NEEDS_PRO} Steps for each assistant: {guide}\n\n\
         ## Tools\n\n\
         {}\n\n\
         {ASK_FIRST}\n\n\
         ## In the browser\n\n\
         {browser}\n\n\
         ## Errors\n\n\
         A failed call returns a `code` that never changes and a `detail` that says how to fix \
         the call. If a tool, its schema or an error gets in your way, report it with \
         `{feedback}`.\n",
        tools.join("\n")
    )
}

#[route(GET "/SKILL.md")]
pub async fn skill_md(cx: &Cx) -> Result<Markdown> {
    let guide = app(cx).url(AI_ASSISTANTS_PATH);
    Ok((
        [
            (header::CONTENT_TYPE, "text/markdown; charset=utf-8"),
            (header::CACHE_CONTROL, CACHED_FOR_AN_HOUR),
        ],
        skill_text(&mcp_address(cx), &guide, |path| app(cx).url(path)),
    ))
}
